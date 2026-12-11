import type { Meeting } from "../data/types";
import { formatDay, formatMinutes } from "../data/sessionApi";
import { Checkbox } from "../components/Checkbox";
import { Icon } from "../components/Icon";
import "./HomeView.css";

type HomeViewProps = {
  meetings: Meeting[];
  liveMeeting?: Meeting;
  whisperReady?: boolean;
  onStart: () => void;
  onOpen: (id: string) => void;
  onToggleNote: (meetingId: string, noteId: string) => void;
};

const WEEK_MS = 7 * 24 * 60 * 60 * 1000;

function preview(meeting: Meeting) {
  const note = meeting.notes.find((n) => n.type === "decision") ?? meeting.notes[0];
  return note?.content ?? meeting.transcript[0]?.text ?? "No notes captured";
}

export function HomeView({
  meetings,
  liveMeeting,
  whisperReady,
  onStart,
  onOpen,
  onToggleNote,
}: HomeViewProps) {
  const past = meetings.filter((m) => m.status === "ended");
  const openActions = past.flatMap((meeting) =>
    meeting.notes
      .filter((n) => n.type === "action" && !n.done)
      .map((note) => ({ note, meeting })),
  );
  const recentCount = past.filter((m) => Date.now() - m.startedAt < WEEK_MS).length;
  const today = new Date().toLocaleDateString(undefined, {
    weekday: "long",
    month: "long",
    day: "numeric",
  });

  return (
    <div className="scroll">
      <div className="doc">
        <h1 className="doc-title">{today}</h1>
        <p className="home-sub">
          {recentCount === 0
            ? "No meetings in the last 7 days"
            : `${recentCount} ${recentCount === 1 ? "meeting" : "meetings"} in the last 7 days`}
        </p>

        {liveMeeting ? (
          <section className="start-card is-live">
            <span className="start-icon">
              <span className="rec-dot" />
            </span>
            <div className="start-text">
              <h2>
                {liveMeeting.title} is {liveMeeting.status === "paused" ? "paused" : "recording"}
              </h2>
              <p>Notes keep collecting while you look around.</p>
            </div>
            <button type="button" className="btn" onClick={() => onOpen(liveMeeting.id)}>
              Return to meeting
            </button>
          </section>
        ) : (
          <section className="start-card">
            <span className="start-icon">
              <Icon name="mic" size={18} />
            </span>
            <div className="start-text">
              <h2>Start a meeting</h2>
              <p>
                {whisperReady
                  ? "Records mic + system audio and transcribes locally with Parakeet. Nothing leaves this device."
                  : "Records your microphone and system audio. Nothing leaves this device."}
              </p>
            </div>
            <button type="button" className="btn btn-primary" onClick={onStart}>
              <span className="rec-glyph" />
              Start recording
            </button>
          </section>
        )}

        <section className="home-section">
          <header className="section-head">
            <h2>Open action items</h2>
            <span className="count">{openActions.length}</span>
          </header>
          {openActions.length === 0 ? (
            <p className="empty home-empty">
              Nothing open. Action items from your meetings collect here.
            </p>
          ) : (
            <ul>
              {openActions.map(({ note, meeting }) => {
                const who =
                  note.ownerLabel ??
                  (note.owner === "you" ? "You" : note.owner === "others" ? "Others" : null);
                return (
                  <li key={note.id} className="action-row">
                    <Checkbox
                      checked={false}
                      label={`Complete: ${note.content}`}
                      onChange={() => onToggleNote(meeting.id, note.id)}
                    />
                    <span className="action-text">
                      {who ? <span className="action-owner">{who}</span> : null}
                      {note.content}
                    </span>
                    <button
                      type="button"
                      className="action-source"
                      onClick={() => onOpen(meeting.id)}
                    >
                      {meeting.title} · {formatDay(meeting.startedAt)}
                    </button>
                  </li>
                );
              })}
            </ul>
          )}
        </section>

        <section className="home-section">
          <header className="section-head">
            <h2>Recent meetings</h2>
          </header>
          {past.length === 0 ? (
            <p className="empty home-empty">Meetings you record will show up here.</p>
          ) : (
            <ul className="recent-list">
              {past.slice(0, 5).map((m) => (
                <li key={m.id}>
                  <button type="button" className="recent-row" onClick={() => onOpen(m.id)}>
                    <span className="recent-main">
                      <span className="recent-title truncate">{m.title}</span>
                      <span className="recent-preview truncate">{preview(m)}</span>
                    </span>
                    <span className="recent-meta">
                      {formatDay(m.startedAt)} ·{" "}
                      {formatMinutes((m.endedAt ?? m.startedAt) - m.startedAt)}
                    </span>
                  </button>
                </li>
              ))}
            </ul>
          )}
        </section>
      </div>
    </div>
  );
}
