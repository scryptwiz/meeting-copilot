import { useEffect, useState } from "react";
import type { AudioStatus, Meeting } from "../data/types";
import { formatClock, formatDuration, formatPlatform } from "../data/sessionApi";
import { Icon } from "../components/Icon";
import { MeetingTitle } from "../components/MeetingTitle";
import { NoteSection, noteOrder } from "../components/NoteSection";
import { TranscriptStream } from "../components/TranscriptStream";
import { Waveform } from "../components/Waveform";
import "./LiveView.css";

type LiveViewProps = {
  meeting: Meeting;
  audio: AudioStatus | null;
  onPause: () => void;
  onResume: () => void;
  onEnd: () => void;
  onToggleNote: (noteId: string) => void;
  onRename: (title: string) => Promise<void> | void;
};

function Level({ label, active, value }: { label: string; active: boolean; value: number }) {
  const width = `${Math.min(100, Math.round(value * 220))}%`;
  return (
    <div className={`level${active ? " is-active" : ""}`}>
      <span className="level-label">{label}</span>
      <span className="level-track" aria-hidden>
        <span className="level-fill" style={{ width }} />
      </span>
      <span className="level-state">{active ? "On" : "Off"}</span>
    </div>
  );
}

export function LiveView({
  meeting,
  audio,
  onPause,
  onResume,
  onEnd,
  onToggleNote,
  onRename,
}: LiveViewProps) {
  const [now, setNow] = useState(Date.now());

  useEffect(() => {
    if (meeting.status !== "live") return;
    const t = window.setInterval(() => setNow(Date.now()), 250);
    return () => window.clearInterval(t);
  }, [meeting.status]);

  const elapsed = now - meeting.startedAt;
  const isPaused = meeting.status === "paused";
  const captureLabel = audio?.message
    ?? (isPaused ? "Microphone and system audio paused" : "Microphone and system audio");

  return (
    <>
      <header className="toolbar">
        <div className="toolbar-group">
          <span className={`rec-pill${isPaused ? " is-paused" : ""}`}>
            {isPaused ? <Icon name="pause" size={11} /> : <span className="rec-dot" />}
            <span className="rec-time" aria-label="Elapsed time">
              {formatDuration(elapsed)}
            </span>
          </span>
          <span className="toolbar-status">{isPaused ? "Paused" : "Recording"}</span>
        </div>
        <div className="toolbar-group">
          {isPaused ? (
            <button type="button" className="btn" onClick={onResume}>
              <Icon name="play" size={13} />
              Resume
            </button>
          ) : (
            <button type="button" className="btn" onClick={onPause}>
              <Icon name="pause" size={13} />
              Pause
            </button>
          )}
          <button type="button" className="btn btn-danger" onClick={onEnd}>
            <Icon name="stop" size={12} />
            End meeting
          </button>
        </div>
      </header>

      <div className="live-body">
        <div className="live-notes is-live">
          <div className="doc">
            <MeetingTitle title={meeting.title} onRename={onRename} />
            <div className="doc-meta">
              <span>
                <Icon name="clock" size={14} />
                Started {formatClock(meeting.startedAt)}
              </span>
              <span>
                <Icon name="monitor" size={14} />
                {formatPlatform(meeting.platform)}
              </span>
            </div>

            {audio && (
              <div className="capture-card">
                <Level
                  label="Mic (you)"
                  active={audio.micActive}
                  value={isPaused ? 0 : audio.micLevel}
                />
                <Level
                  label="System (others)"
                  active={audio.systemActive}
                  value={isPaused ? 0 : audio.systemLevel}
                />
                <p className="capture-msg">{audio.message}</p>
              </div>
            )}

            {meeting.notes.length > 0 ? (
              noteOrder.map((type) => (
                <NoteSection
                  key={type}
                  type={type}
                  notes={meeting.notes}
                  startedAt={meeting.startedAt}
                  onToggle={onToggleNote}
                />
              ))
            ) : (
              <div className="live-empty">
                <Icon name="mic" size={18} />
                <p>
                  {isPaused
                    ? "Recording is paused. Resume when you're ready."
                    : "Listening. Action items, decisions and questions show up here as they come up."}
                </p>
              </div>
            )}
          </div>
        </div>

        <aside className="live-transcript">
          <header className="pane-head">
            <h2>Transcript</h2>
            <span className="count">{meeting.transcript.length}</span>
          </header>
          <TranscriptStream
            chunks={meeting.transcript}
            follow
            emptyLabel="Waiting for someone to speak…"
          />
          <footer className="pane-foot">
            <Waveform active={!isPaused && !!audio?.micActive} />
            {captureLabel}
          </footer>
        </aside>
      </div>
    </>
  );
}
