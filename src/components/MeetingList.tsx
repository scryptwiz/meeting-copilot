import type { Meeting } from "../data/types";
import { formatClock, formatDay, formatMinutes } from "../data/sessionApi";

type MeetingListProps = {
  meetings: Meeting[];
  selectedId: string | null;
  emptyLabel: string;
  onOpen: (id: string) => void;
};

function groupByDay(meetings: Meeting[]) {
  const groups: Array<{ label: string; items: Meeting[] }> = [];
  for (const m of meetings) {
    const label = formatDay(m.startedAt);
    const last = groups[groups.length - 1];
    if (last?.label === label) last.items.push(m);
    else groups.push({ label, items: [m] });
  }
  return groups;
}

export function MeetingList({ meetings, selectedId, emptyLabel, onOpen }: MeetingListProps) {
  if (!meetings.length) {
    return <p className="empty meeting-list-empty">{emptyLabel}</p>;
  }

  return (
    <>
      {groupByDay(meetings).map((group) => (
        <section key={group.label} className="sidebar-group">
          <h2 className="sidebar-label">{group.label}</h2>
          <ul>
            {group.items.map((m) => (
              <li key={m.id}>
                <button
                  type="button"
                  className={`nav-item meeting-item${m.id === selectedId ? " is-active" : ""}`}
                  onClick={() => onOpen(m.id)}
                >
                  <span className="meeting-item-title truncate">{m.title}</span>
                  <span className="meeting-item-meta">
                    {formatClock(m.startedAt)} ·{" "}
                    {formatMinutes((m.endedAt ?? m.startedAt) - m.startedAt)}
                  </span>
                </button>
              </li>
            ))}
          </ul>
        </section>
      ))}
    </>
  );
}
