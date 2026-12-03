import type { Note, NoteType } from "../data/types";
import { formatOffset } from "../data/sessionApi";
import { Checkbox } from "./Checkbox";
import "./NoteSection.css";

export const noteOrder: NoteType[] = ["action", "decision", "question", "highlight"];

const labels: Record<NoteType, string> = {
  action: "Action items",
  decision: "Decisions",
  question: "Questions",
  highlight: "You said",
};

type NoteSectionProps = {
  type: NoteType;
  notes: Note[];
  startedAt: number;
  onToggle: (noteId: string) => void;
};

function Marker({ type, note, onToggle }: { type: NoteType; note: Note; onToggle: () => void }) {
  if (type === "action") {
    return (
      <Checkbox
        checked={!!note.done}
        label={`${note.done ? "Reopen" : "Complete"}: ${note.content}`}
        onChange={onToggle}
      />
    );
  }
  if (type === "question") {
    return (
      <span className="marker-question" aria-hidden="true">
        ?
      </span>
    );
  }
  if (type === "decision") return <span className="marker-decision" aria-hidden="true" />;
  return <span className="marker-quote" aria-hidden="true" />;
}

function ownerLabel(note: Note) {
  return note.ownerLabel ?? (note.owner === "you" ? "You" : note.owner === "others" ? "Others" : "Unknown");
}

function groupActions(notes: Note[]) {
  const groups = new Map<string, Note[]>();
  for (const n of notes) {
    const key = ownerLabel(n);
    const list = groups.get(key) ?? [];
    list.push(n);
    groups.set(key, list);
  }
  const keys = [
    ...[...groups.keys()].filter((k) => k === "You"),
    ...[...groups.keys()].filter((k) => k !== "You").sort(),
  ];
  return keys.map((key) => ({ key, items: groups.get(key) ?? [] }));
}

export function NoteSection({ type, notes, startedAt, onToggle }: NoteSectionProps) {
  const items = notes.filter((n) => n.type === type);
  if (!items.length) return null;

  if (type === "action") {
    const groups = groupActions(items);
    return (
      <section className={`note-section note-section-${type}`}>
        <h2 className="note-section-title">
          {labels[type]}
          <span className="count">{items.length}</span>
        </h2>
        {groups.map(({ key, items: groupItems }) => (
          <div key={key} className="action-owner-group">
            <h3 className="action-owner-label">{key}</h3>
            <ul>
              {groupItems.map((n) => (
                <li key={n.id} className={`note-row${n.done ? " is-done" : ""}`}>
                  <span className="note-marker">
                    <Marker type={type} note={n} onToggle={() => onToggle(n.id)} />
                  </span>
                  <span className="note-text">{n.content}</span>
                  <time className="note-time">{formatOffset(n.createdAt - startedAt)}</time>
                </li>
              ))}
            </ul>
          </div>
        ))}
      </section>
    );
  }

  return (
    <section className={`note-section note-section-${type}`}>
      <h2 className="note-section-title">
        {labels[type]}
        <span className="count">{items.length}</span>
      </h2>
      <ul>
        {items.map((n) => (
          <li key={n.id} className={`note-row${n.done ? " is-done" : ""}`}>
            <span className="note-marker">
              <Marker type={type} note={n} onToggle={() => onToggle(n.id)} />
            </span>
            <span className="note-text">{n.content}</span>
            <time className="note-time">{formatOffset(n.createdAt - startedAt)}</time>
          </li>
        ))}
      </ul>
    </section>
  );
}
