import type { Meeting, Note, TranscriptChunk } from "./types";

function id(prefix: string) {
  return `${prefix}_${Math.random().toString(36).slice(2, 9)}`;
}

const dayAgo = Date.now() - 1000 * 60 * 60 * 26;
const threeDaysAgo = Date.now() - 1000 * 60 * 60 * 72;

export const seedMeetings: Meeting[] = [
  {
    id: "mtg_seed_1",
    title: "Product sync",
    startedAt: dayAgo,
    endedAt: dayAgo + 1000 * 60 * 32,
    status: "ended",
    platform: "macos",
    transcript: [
      {
        id: "c1",
        tStart: 12,
        tEnd: 18,
        speaker: "others",
        text: "Can we ship the notes export this week?",
      },
      {
        id: "c2",
        tStart: 19,
        tEnd: 28,
        speaker: "you",
        text: "Yes, I'll take the Markdown export and aim for Thursday.",
      },
      {
        id: "c3",
        tStart: 40,
        tEnd: 48,
        speaker: "others",
        text: "We decided to keep everything local first for v1.",
      },
    ],
    notes: [
      {
        id: "n1",
        type: "question",
        content: "Can we ship the notes export this week?",
        sourceChunkId: "c1",
        createdAt: dayAgo + 12000,
      },
      {
        id: "n2",
        type: "action",
        content: "Ship Markdown export by Thursday",
        sourceChunkId: "c2",
        createdAt: dayAgo + 19000,
        owner: "you",
        ownerLabel: "You",
      },
      {
        id: "n2b",
        type: "action",
        content: "Share the export template with the team",
        sourceChunkId: "c1",
        createdAt: dayAgo + 21000,
        owner: "others",
        ownerLabel: "Others",
      },
      {
        id: "n3",
        type: "decision",
        content: "Keep v1 fully local first, no cloud sync",
        sourceChunkId: "c3",
        createdAt: dayAgo + 40000,
      },
    ],
  },
  {
    id: "mtg_seed_2",
    title: "Design critique",
    startedAt: threeDaysAgo,
    endedAt: threeDaysAgo + 1000 * 60 * 48,
    status: "ended",
    platform: "windows",
    transcript: [
      {
        id: "c4",
        tStart: 5,
        tEnd: 14,
        speaker: "others",
        text: "What should the live view prioritize?",
      },
      {
        id: "c5",
        tStart: 15,
        tEnd: 26,
        speaker: "you",
        text: "Questions and actions first. Transcript as a secondary pane.",
      },
    ],
    notes: [
      {
        id: "n4",
        type: "question",
        content: "What should the live view prioritize?",
        sourceChunkId: "c4",
        createdAt: threeDaysAgo + 5000,
      },
      {
        id: "n5",
        type: "decision",
        content: "Live view prioritizes questions and actions over raw transcript",
        sourceChunkId: "c5",
        createdAt: threeDaysAgo + 15000,
      },
      {
        id: "n6",
        type: "highlight",
        content: "Questions and actions first, transcript secondary",
        sourceChunkId: "c5",
        createdAt: threeDaysAgo + 16000,
      },
    ],
  },
];

/** Scripted “live” events for the mock session simulator */
export const liveScript: Array<
  | { atMs: number; kind: "chunk"; chunk: Omit<TranscriptChunk, "id"> }
  | { atMs: number; kind: "note"; note: Omit<Note, "id" | "createdAt"> }
> = [
  {
    atMs: 1200,
    kind: "chunk",
    chunk: {
      tStart: 1,
      tEnd: 6,
      speaker: "others",
      text: "Thanks for joining. What's the goal for today?",
    },
  },
  {
    atMs: 1400,
    kind: "note",
    note: {
      type: "question",
      content: "What's the goal for today?",
    },
  },
  {
    atMs: 4200,
    kind: "chunk",
    chunk: {
      tStart: 7,
      tEnd: 14,
      speaker: "you",
      text: "I want us to lock the capture approach for Mac and Windows.",
    },
  },
  {
    atMs: 4500,
    kind: "note",
    note: {
      type: "highlight",
      content: "Lock capture approach for Mac and Windows",
    },
  },
  {
    atMs: 7800,
    kind: "chunk",
    chunk: {
      tStart: 18,
      tEnd: 26,
      speaker: "others",
      text: "Should we support mobile in the first release?",
    },
  },
  {
    atMs: 8000,
    kind: "note",
    note: {
      type: "question",
      content: "Should we support mobile in the first release?",
    },
  },
  {
    atMs: 11000,
    kind: "chunk",
    chunk: {
      tStart: 28,
      tEnd: 36,
      speaker: "you",
      text: "No, desktop only. I'll draft the mic plus loopback plan.",
    },
  },
  {
    atMs: 11200,
    kind: "note",
    note: {
      type: "decision",
      content: "v1 is desktop only on macOS and Windows",
    },
  },
  {
    atMs: 11400,
    kind: "note",
    note: {
      type: "action",
      content: "Draft mic + loopback capture plan",
      owner: "you",
      ownerLabel: "You",
    },
  },
  {
    atMs: 15000,
    kind: "chunk",
    chunk: {
      tStart: 40,
      tEnd: 48,
      speaker: "others",
      text: "Great. We decided local Whisper is the transcription path.",
    },
  },
  {
    atMs: 15200,
    kind: "note",
    note: {
      type: "decision",
      content: "Use local Whisper for transcription",
    },
  },
  {
    atMs: 19000,
    kind: "chunk",
    chunk: {
      tStart: 52,
      tEnd: 60,
      speaker: "others",
      text: "Any open questions before we wrap?",
    },
  },
  {
    atMs: 19200,
    kind: "note",
    note: {
      type: "question",
      content: "Any open questions before we wrap?",
    },
  },
];

export function newMeetingId() {
  return id("mtg");
}

export function newChunkId() {
  return id("chk");
}

export function newNoteId() {
  return id("note");
}

export function defaultLiveTitle() {
  const hour = new Date().getHours();
  if (hour < 12) return "Morning meeting";
  if (hour < 17) return "Afternoon meeting";
  return "Evening meeting";
}
