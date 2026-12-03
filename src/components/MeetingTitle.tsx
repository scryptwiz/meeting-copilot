import { useEffect, useId, useRef, useState } from "react";
import "./MeetingTitle.css";

type MeetingTitleProps = {
  title: string;
  onRename: (title: string) => Promise<void> | void;
};

export function MeetingTitle({ title, onRename }: MeetingTitleProps) {
  const inputId = useId();
  const [editing, setEditing] = useState(false);
  const [draft, setDraft] = useState(title);
  const [saving, setSaving] = useState(false);
  const inputRef = useRef<HTMLInputElement>(null);

  useEffect(() => {
    if (!editing) setDraft(title);
  }, [title, editing]);

  useEffect(() => {
    if (editing) {
      inputRef.current?.focus();
      inputRef.current?.select();
    }
  }, [editing]);

  async function commit() {
    const next = draft.trim();
    if (!next || next === title) {
      setDraft(title);
      setEditing(false);
      return;
    }
    setSaving(true);
    try {
      await onRename(next.slice(0, 120));
      setEditing(false);
    } catch {
      setDraft(title);
      setEditing(false);
    } finally {
      setSaving(false);
    }
  }

  if (editing) {
    return (
      <form
        className="meeting-title-form"
        onSubmit={(e) => {
          e.preventDefault();
          void commit();
        }}
      >
        <label className="sr-only" htmlFor={inputId}>
          Meeting title
        </label>
        <input
          id={inputId}
          ref={inputRef}
          className="meeting-title-input"
          value={draft}
          maxLength={120}
          disabled={saving}
          placeholder="Meeting title"
          onChange={(e) => setDraft(e.target.value)}
          onBlur={() => void commit()}
          onKeyDown={(e) => {
            if (e.key === "Escape") {
              setDraft(title);
              setEditing(false);
            }
          }}
        />
      </form>
    );
  }

  return (
    <button
      type="button"
      className="meeting-title-btn"
      onClick={() => setEditing(true)}
      title="Rename meeting"
      aria-label={`Rename meeting: ${title}`}
    >
      <h1 className="doc-title">{title}</h1>
      <span className="meeting-title-hint">Rename</span>
    </button>
  );
}
