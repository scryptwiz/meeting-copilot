export type Speaker = "you" | "others" | "unknown";

export type NoteType = "question" | "decision" | "action" | "highlight";

export type MeetingStatus = "live" | "paused" | "ended";

export interface TranscriptChunk {
  id: string;
  tStart: number;
  tEnd: number;
  speaker: Speaker;
  text: string;
}

export interface Note {
  id: string;
  type: NoteType;
  content: string;
  sourceChunkId?: string;
  createdAt: number;
  done?: boolean;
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

export type SessionEvent =
  | { kind: "meeting"; meeting: Meeting }
  | { kind: "chunk"; meetingId: string; chunk: TranscriptChunk }
  | { kind: "note"; meetingId: string; note: Note }
  | { kind: "status"; meetingId: string; status: MeetingStatus };
