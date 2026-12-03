import { useState } from "react";
import type { Meeting } from "../data/types";
import {
  formatClock,
  formatDay,
  formatMinutes,
  formatPlatform,
  meetingToMarkdown,
} from "../data/sessionApi";
import { Icon } from "../components/Icon";
import { MeetingTitle } from "../components/MeetingTitle";
import { NoteSection, noteOrder } from "../components/NoteSection";
import { TranscriptStream } from "../components/TranscriptStream";
import "./DetailView.css";

type DetailViewProps = {
  meeting: Meeting;
  onBack: () => void;
  onToggleNote: (noteId: string) => void;
  onRename: (title: string) => Promise<void> | void;
};

type Tab = "notes" | "transcript";

export function DetailView({ meeting, onBack, onToggleNote, onRename }: DetailViewProps) {
  const [tab, setTab] = useState<Tab>("notes");
  const [copied, setCopied] = useState(false);
  const duration = formatMinutes((meeting.endedAt ?? meeting.startedAt) - meeting.startedAt);

  async function copyMarkdown() {
    await navigator.clipboard.writeText(meetingToMarkdown(meeting));
    setCopied(true);
    window.setTimeout(() => setCopied(false), 1600);
  }

  return (
    <>
      <header className="toolbar">
        <nav className="crumbs" aria-label="Breadcrumb">
          <button type="button" className="crumb-link" onClick={onBack}>
            Home
          </button>
          <Icon name="chevron-right" size={12} />
          <span className="crumb-current truncate">{meeting.title}</span>
        </nav>
        <button type="button" className="btn" onClick={copyMarkdown}>
          <Icon name={copied ? "check" : "copy"} size={14} />
          {copied ? "Copied" : "Copy notes"}
        </button>
      </header>

      <div className="scroll">
        <article className="doc">
          <MeetingTitle title={meeting.title} onRename={onRename} />
          <div className="doc-meta">
            <span>
              <Icon name="calendar" size={14} />
              {formatDay(meeting.startedAt)} at {formatClock(meeting.startedAt)}
            </span>
            <span>
              <Icon name="clock" size={14} />
              {duration}
            </span>
            <span>
              <Icon name="monitor" size={14} />
              {formatPlatform(meeting.platform)}
            </span>
          </div>

          <div className="tabs" role="tablist">
            <button
              type="button"
              role="tab"
              className="tab"
              aria-selected={tab === "notes"}
              onClick={() => setTab("notes")}
            >
              Notes
              <span className="count">{meeting.notes.length}</span>
            </button>
            <button
              type="button"
              role="tab"
              className="tab"
              aria-selected={tab === "transcript"}
              onClick={() => setTab("transcript")}
            >
              Transcript
              <span className="count">{meeting.transcript.length}</span>
            </button>
          </div>

          <div className="detail-panel" role="tabpanel">
            {tab === "notes" ? (
              meeting.notes.length ? (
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
                <p className="empty detail-empty">No notes were captured in this meeting.</p>
              )
            ) : (
              <TranscriptStream
                chunks={meeting.transcript}
                emptyLabel="No transcript was captured in this meeting."
              />
            )}
          </div>
        </article>
      </div>
    </>
  );
}
