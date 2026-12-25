import { expect, test } from "vitest";
import { NOTES_PROPERTY, noteLinks, notesOf } from "./notes";
import { makePiece } from "./testFixtures";

const urls = (text: string) => noteLinks(text).map((l) => l.url);

test("the notes of a piece are read from its property", () => {
  expect(notesOf(makePiece())).toBe("");
  const properties = [{ name: NOTES_PROPERTY, value: "a\nb" }];
  expect(notesOf(makePiece({}, { properties }))).toBe("a\nb");
});

test("addresses are found between words and lines, each once", () => {
  expect(
    urls("Oak https://a.example/x?p=1&q=2 199.-\nhttp://b.example/\nhttp://b.example/"),
  ).toEqual(["https://a.example/x?p=1&q=2", "http://b.example/"]);
  expect(urls("no address: a.example, 12.50")).toEqual([]);
});

test("punctuation and brackets around an address do not belong to it", () => {
  expect(urls("(see https://a.example/x). Or https://a.example/y, https://a.example/z!")).toEqual([
    "https://a.example/x",
    "https://a.example/y",
    "https://a.example/z",
  ]);
  expect(urls("https://a.example/Table_(oak)")).toEqual(["https://a.example/Table_(oak)"]);
});

test("www addresses open with https, other schemes are no links", () => {
  expect(noteLinks("www.shop.example/p/1/")).toEqual([
    { url: "https://www.shop.example/p/1/", label: "shop.example/p/1" },
  ]);
  expect(urls("javascript:alert(1) file:///C:/x https://")).toEqual([]);
});
