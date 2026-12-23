// Files from the server while the connection comes and goes: a phone sleeps, a VPN connects
// again, the server is updated.

import { platform } from "../platform";

/** Pauses before asking again, in ms: longer than an update of the server takes. */
const PAUSES = [1000, 3000, 10_000, 30_000];

/** The server did not answer for a long time. Says nothing about the file. */
export class Unreachable extends Error {}

/**
 * Asks for a file until the server answers, also that there is none. The desktop app has its
 * files at hand: what cannot be read there is missing.
 */
export async function reach(url: string): Promise<Response> {
  for (let i = 0; ; i++) {
    const res = await fetch(url).catch(() => null);
    if (res && res.status < 500) return res;
    if (!platform.can.server) return res ?? new Response(null, { status: 404 });
    if (i === PAUSES.length) throw new Unreachable(`no answer for ${url}`);
    await new Promise((resolve) => setTimeout(resolve, PAUSES[i]));
  }
}
