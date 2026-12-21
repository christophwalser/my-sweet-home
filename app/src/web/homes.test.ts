import { afterEach, expect, test, vi } from "vitest";
import { homeAddress, homeOfAddress, homes, type ServerError } from "./homes";

const NAME = "Müller & Söhne 100% #2";

afterEach(() => void vi.unstubAllGlobals());

/** Answers every request with `answer`; returns the requests. */
function serverAnswers(answer: () => Response | Promise<Response>) {
  const requests: { url: string; init?: RequestInit }[] = [];
  vi.stubGlobal("fetch", async (url: string, init?: RequestInit) => {
    requests.push({ url, init });
    return answer();
  });
  return requests;
}

test("addresses of homes survive special characters", () => {
  for (const name of [NAME, "Haus.v2", "a+b", "100%25", "ß?=&", "'(x)!*"]) {
    const { pathname, search, hash } = new URL(homeAddress(name), "https://homes.test");
    expect([pathname, search, hash]).toEqual([homeAddress(name), "", ""]);
    expect(homeOfAddress(pathname)).toBe(name);
  }
  expect(homeOfAddress("/")).toBeNull();
  expect(homeOfAddress("/home/")).toBeNull();
  expect(homeOfAddress("/home/%E0%A4%A")).toBeNull();
});

test("requests name the home in their address", async () => {
  const requests = serverAnswers(() => Response.json({ name: "Neu" }));
  await expect(homes.rename(NAME, "Neu")).resolves.toBe("Neu");
  expect(requests[0].url).toBe(`/api/homes/${encodeURIComponent(NAME)}/rename`);
  expect(requests[0].init?.method).toBe("POST");
  expect(requests[0].init?.body).toBe('{"to":"Neu"}');
});

test("an answer without content is fine", async () => {
  serverAnswers(() => new Response(null, { status: 204 }));
  await expect(homes.remove(NAME)).resolves.toBeUndefined();
});

test("errors carry the code and the text of the server", async () => {
  serverAnswers(() =>
    Response.json({ code: "exists", error: "a home with this name exists" }, { status: 409 }),
  );
  const error = (await homes.rename("a", "b").catch((e) => e)) as ServerError;
  expect(error.code).toBe("exists");
  expect(String(error)).toBe("Error: a home with this name exists");
});

test("an answer of the proxy is told by its number", async () => {
  serverAnswers(() => new Response("<html>", { status: 502 }));
  const error = (await homes.list().catch((e) => e)) as ServerError;
  expect(error.code).toBe("http");
  expect(error.message).toBe("the server answered 502");
  serverAnswers(() => new Response("<html>", { status: 413 }));
  const large = (await homes.list().catch((e) => e)) as ServerError;
  expect(large.code).toBe("size");
});

test("no answer means the connection is lost", async () => {
  serverAnswers(() => Promise.reject(new TypeError("Failed to fetch")));
  const error = (await homes.list().catch((e) => e)) as ServerError;
  expect(error.code).toBe("lost");
});
