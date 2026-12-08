export type Speaker = "you" | "others" | "unknown";

export type NoteType = "question" | "decision" | "action" | "highlight";

export type MeetingStatus = "live" | "paused" | "ended";

export interface TranscriptChunk {
  id: string;
  tStart: number;
  tEnd: number;
  speaker: Speaker;
  text: string;
  /** Rough draft still being refined (WhisperFlow-style settle). */
  provisional?: boolean;
}

export interface Note {
  id: string;
  type: NoteType;
  content: string;
  sourceChunkId?: string;
  createdAt: number;
  done?: boolean;
  /** Who owns the note — especially useful for action items (You / Others / name). */
  owner?: Speaker;
  ownerLabel?: string;
}

export interface Meeting {
  id: string;
  title: string;
  startedAt: number;
  endedAt?: number;
  status: MeetingStatus;
  platform: "macos" | "windows";
  transcript: TranscriptChunk[];
  notes: Note[];
}

export type AudioStatus = {
  meetingId: string;
  micActive: boolean;
  systemActive: boolean;
  micLevel: number;
  systemLevel: number;
  message: string;
};

export type SessionEvent =
  | { kind: "meeting"; meeting: Meeting }
  | { kind: "chunk"; meetingId: string; chunk: TranscriptChunk }
  | { kind: "chunkRevised"; meetingId: string; chunk: TranscriptChunk }
  | { kind: "note"; meetingId: string; note: Note }
  | { kind: "status"; meetingId: string; status: MeetingStatus }
  | ({ kind: "audio" } & AudioStatus);
