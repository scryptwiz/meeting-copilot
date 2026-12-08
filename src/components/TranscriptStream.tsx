import { useEffect, useRef } from "react";
import type { TranscriptChunk } from "../data/types";
import { formatOffset } from "../data/sessionApi";
import "./TranscriptStream.css";

type TranscriptStreamProps = {
  chunks: TranscriptChunk[];
  /** Scroll inside its own container and stick to the newest line. */
  follow?: boolean;
  emptyLabel: string;
};

function speakerLabel(speaker: TranscriptChunk["speaker"]) {
  if (speaker === "you") return "You";
  if (speaker === "others") return "Others";
  return "Room";
}

export function TranscriptStream({ chunks, follow, emptyLabel }: TranscriptStreamProps) {
  const ref = useRef<HTMLDivElement>(null);
  const pinned = useRef(true);

  const latestText = chunks.length ? chunks[chunks.length - 1]?.text : "";
  useEffect(() => {
    const el = ref.current;
    if (follow && el && pinned.current) el.scrollTop = el.scrollHeight;
  }, [follow, chunks.length, latestText]);

  function onScroll() {
    const el = ref.current;
    if (!el) return;
    pinned.current = el.scrollHeight - el.scrollTop - el.clientHeight < 48;
  }

  return (
    <div
      ref={ref}
      className={`transcript${follow ? " is-following" : ""}`}
      onScroll={follow ? onScroll : undefined}
    >
      {chunks.length === 0 ? (
        <p className="empty">{emptyLabel}</p>
      ) : (
        <ol className="transcript-lines">
          {chunks.map((c) => (
            <li
              key={c.id}
              className={`transcript-line speaker-${c.speaker}${c.provisional ? " is-provisional" : ""}`}
            >
              <div className="transcript-meta">
                <span className="transcript-speaker">{speakerLabel(c.speaker)}</span>
                <time>{formatOffset(c.tStart * 1000)}</time>
              </div>
              <p>{c.text}</p>
            </li>
          ))}
        </ol>
      )}
    </div>
  );
}
