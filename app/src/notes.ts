// Notes of the user on a piece of furniture, e.g. links to products (set with
// `furniture_update`).

import type { Piece } from "./model";

export const NOTES_PROPERTY = "mySweetHome.notes";

/** The notes on a piece, "" without any. */
export function notesOf(piece: Piece): string {
  return piece.properties?.find((pr) => pr.name === NOTES_PROPERTY)?.value ?? "";
}

export type NoteLink = { url: string; label: string };

/** Punctuation after an address belongs to the sentence; so does a bracket it does not open. */
function withoutSentenceEnd(address: string): string {
  let a = address;
  for (;;) {
    const last = a.slice(-1);
    const opening = last === ")" ? "(" : last === "]" ? "[" : null;
    const unopened = opening !== null && a.split(last).length > a.split(opening).length;
    if (!unopened && !/[.,;:!?'*]/.test(last)) return a;
    a = a.slice(0, -1);
  }
}

/** The web addresses in a text, each once, in their order; only `http` and `https`. */
export function noteLinks(text: string): NoteLink[] {
  const links = new Map<string, NoteLink>();
  for (const [found] of text.matchAll(/(?:https?:\/\/|\bwww\.)[^\s<>"„“”«»]+/gi)) {
    const address = withoutSentenceEnd(found);
    try {
      const url = new URL(/^https?:/i.test(address) ? address : `https://${address}`);
      const label = `${url.host.replace(/^www\./, "")}${url.pathname.replace(/\/$/, "")}`;
      if (!links.has(url.href)) links.set(url.href, { url: url.href, label });
    } catch {
      // Not an address after all, e.g. "https://" alone
    }
  }
  return [...links.values()];
}
