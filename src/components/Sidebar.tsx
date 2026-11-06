import { useState } from "react";
import type { Meeting } from "../data/types";
import { Icon } from "./Icon";
import { MeetingList } from "./MeetingList";
import "./Sidebar.css";

type SidebarProps = {
  meetings: Meeting[];
  liveMeeting?: Meeting;
  selectedId: string | null;
  isHome: boolean;
  onHome: () => void;
  onNew: () => void;
  onOpen: (id: string) => void;
};

function matches(meeting: Meeting, query: string) {
  const q = query.trim().toLowerCase();
  if (!q) return true;
  return (
    meeting.title.toLowerCase().includes(q) ||
    meeting.notes.some((n) => n.content.toLowerCase().includes(q)) ||
    meeting.transcript.some((c) => c.text.toLowerCase().includes(q))
  );
}

export function Sidebar({
  meetings,
  liveMeeting,
  selectedId,
  isHome,
  onHome,
  onNew,
  onOpen,
}: SidebarProps) {
  const [query, setQuery] = useState("");
  const past = meetings.filter((m) => m.status === "ended" && matches(m, query));
  const isPaused = liveMeeting?.status === "paused";

  return (
    <aside className="sidebar">
      <div className="sidebar-head">
        <button type="button" className="wordmark" onClick={onHome}>
          <span className="wordmark-mark">
            <Icon name="logo" size={14} />
          </span>
          Meeting Copilot
        </button>
      </div>

      <div className="sidebar-actions">
        <button
          type="button"
          className="btn btn-primary btn-block"
          onClick={onNew}
          disabled={!!liveMeeting}
          title={liveMeeting ? "End the current meeting to start a new one" : undefined}
        >
          <Icon name="plus" />
          New meeting
        </button>
        <label className="search">
          <Icon name="search" size={14} />
          <input
            type="search"
            placeholder="Search meetings"
            aria-label="Search meetings"
            value={query}
            onChange={(e) => setQuery(e.target.value)}
          />
        </label>
      </div>

      <nav className="sidebar-scroll">
        <button
          type="button"
          className={`nav-item${isHome ? " is-active" : ""}`}
          onClick={onHome}
        >
          <Icon name="home" />
          Home
        </button>

        {liveMeeting && (
          <section className="sidebar-group">
            <h2 className="sidebar-label">Now</h2>
            <button
              type="button"
              className={`nav-item meeting-item is-live${
                selectedId === liveMeeting.id ? " is-active" : ""
              }`}
              onClick={() => onOpen(liveMeeting.id)}
            >
              <span className="meeting-item-title truncate">{liveMeeting.title}</span>
              <span className="meeting-item-meta">
                {isPaused ? <Icon name="pause" size={10} /> : <span className="rec-dot" />}
                {isPaused ? "Paused" : "Recording"}
              </span>
            </button>
          </section>
        )}

        <MeetingList
          meetings={past}
          selectedId={selectedId}
          onOpen={onOpen}
          emptyLabel={
            query.trim()
              ? `No meetings match “${query.trim()}”`
              : "Meetings you record will show up here."
          }
        />
      </nav>

      <footer className="sidebar-foot">
        <Icon name="lock" size={13} />
        Stored on this device
      </footer>
    </aside>
  );
}
