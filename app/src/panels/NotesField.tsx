// Notes on a piece of furniture with the web addresses in them as links.

import { useEffect, useRef, useState } from "react";
import { t } from "../i18n";
import { noteLinks } from "../notes";
import { useUi } from "../ui/uiStore";

/**
 * Commits when the field is left. Give it the ID of the piece as `key`: a click on another piece
 * may replace the field before it loses the focus, and then it commits on its way out.
 */
export default function NotesField({
  id,
  value,
  onCommit,
}: {
  id: string;
  value: string;
  onCommit: (notes: string) => void;
}) {
  const [text, setText] = useState(value);
  /** The text last committed or given, to commit each change once */
  const known = useRef(value);
  const input = useRef<HTMLTextAreaElement>(null);
  const latest = useRef({ text, onCommit });
  latest.current = { text, onCommit };

  // Changed from outside (undo, CLI, MCP)
  useEffect(() => {
    known.current = value;
    setText(value);
  }, [value]);

  const commit = useRef(() => {
    const typed = latest.current.text;
    if (typed.trim() === known.current.trim()) return;
    known.current = typed;
    latest.current.onCommit(typed);
  }).current;
  useEffect(() => commit, [commit]);

  // "Edit notes" of the context menu
  const wanted = useUi((s) => s.editingNotes === id);
  useEffect(() => {
    if (!wanted) return;
    useUi.getState().setEditingNotes(null);
    input.current?.focus();
    input.current?.scrollIntoView?.({ block: "nearest" });
  }, [wanted]);

  const links = noteLinks(text);
  return (
    <div className="notes-field">
      <label>
        <span className="prop-label">{t("Notes")}</span>
        <textarea
          ref={input}
          value={text}
          rows={Math.min(10, Math.max(2, text.split("\n").length))}
          placeholder={t("Links to products, prices, ideas…")}
          onChange={(e) => setText(e.currentTarget.value)}
          onBlur={commit}
          onKeyDown={(e) => {
            if (e.key === "Enter" && (e.ctrlKey || e.metaKey)) e.currentTarget.blur();
            else if (e.key === "Escape") {
              // Takes the typed text back, like the other fields
              e.stopPropagation();
              latest.current.text = known.current;
              setText(known.current);
              e.currentTarget.blur();
            }
          }}
        />
      </label>
      {links.length > 0 && (
        <ul className="notes-links">
          {links.map((l) => (
            <li key={l.url}>
              {/* In the desktop app the opener plugin hands these links to the browser */}
              <a href={l.url} target="_blank" rel="noopener noreferrer" title={l.url}>
                {l.label}
              </a>
            </li>
          ))}
        </ul>
      )}
    </div>
  );
}
