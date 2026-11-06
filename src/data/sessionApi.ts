/**
 * Thin session adapter.
 * Mock now. Later swap internals for Tauri `invoke` / event listeners.
 */
import type { Meeting, SessionEvent } from "./types";
import {
  defaultLiveTitle,
  liveScript,
  newChunkId,
  newMeetingId,
  newNoteId,
  seedMeetings,
} from "./mockMeetings";

type Listener = (event: SessionEvent) => void;

let meetings: Meeting[] = structuredClone(seedMeetings);
let activeId: string | null = null;
let paused = false;
let timers: number[] = [];
const listeners = new Set<Listener>();

function emit(event: SessionEvent) {
  listeners.forEach((l) => l(event));
}

function clearTimers() {
  timers.forEach((t) => window.clearTimeout(t));
  timers = [];
}

function findMeeting(id: string) {
  return meetings.find((m) => m.id === id);
}

function bump(meeting: Meeting) {
  meetings = meetings.map((m) => (m.id === meeting.id ? meeting : m));
  emit({ kind: "meeting", meeting: { ...meeting } });
}

function scheduleLive(meetingId: string) {
  clearTimers();
  for (const step of liveScript) {
    const handle = window.setTimeout(() => {
      if (paused || activeId !== meetingId) return;
      const meeting = findMeeting(meetingId);
      if (!meeting || meeting.status !== "live") return;

      if (step.kind === "chunk") {
        const chunk = { ...step.chunk, id: newChunkId() };
        meeting.transcript = [...meeting.transcript, chunk];
        bump(meeting);
        emit({ kind: "chunk", meetingId, chunk });
      } else {
        const note = {
          ...step.note,
          id: newNoteId(),
          createdAt: Date.now(),
        };
        meeting.notes = [...meeting.notes, note];
        bump(meeting);
        emit({ kind: "note", meetingId, note });
      }
    }, step.atMs);
    timers.push(handle);
  }
}

export const sessionApi = {
  listMeetings(): Meeting[] {
    return meetings
      .map((m) => ({
        ...m,
        transcript: [...m.transcript],
        notes: [...m.notes],
      }))
      .sort((a, b) => b.startedAt - a.startedAt);
  },

  getMeeting(id: string): Meeting | undefined {
    const m = findMeeting(id);
    return m ? { ...m, transcript: [...m.transcript], notes: [...m.notes] } : undefined;
  },

  getActiveMeeting(): Meeting | undefined {
    return activeId ? this.getMeeting(activeId) : undefined;
  },

  subscribe(listener: Listener): () => void {
    listeners.add(listener);
    return () => listeners.delete(listener);
  },

  async startMeeting(): Promise<Meeting> {
    if (activeId) {
      await this.endMeeting(activeId);
    }

    const meeting: Meeting = {
      id: newMeetingId(),
      title: defaultLiveTitle(),
      startedAt: Date.now(),
      status: "live",
      platform: navigator.userAgent.includes("Win") ? "windows" : "macos",
      transcript: [],
      notes: [],
    };

    meetings = [meeting, ...meetings];
    activeId = meeting.id;
    paused = false;
    emit({ kind: "meeting", meeting: { ...meeting } });
    emit({ kind: "status", meetingId: meeting.id, status: "live" });
    scheduleLive(meeting.id);
    return { ...meeting };
  },

  async pauseMeeting(id: string): Promise<void> {
    const meeting = findMeeting(id);
    if (!meeting || meeting.status !== "live") return;
    paused = true;
    meeting.status = "paused";
    bump(meeting);
    emit({ kind: "status", meetingId: id, status: "paused" });
  },

  async resumeMeeting(id: string): Promise<void> {
    const meeting = findMeeting(id);
    if (!meeting || meeting.status !== "paused") return;
    paused = false;
    meeting.status = "live";
    bump(meeting);
    emit({ kind: "status", meetingId: id, status: "live" });
  },

  async endMeeting(id: string): Promise<Meeting | undefined> {
    clearTimers();
    const meeting = findMeeting(id);
    if (!meeting) return undefined;
    meeting.status = "ended";
    meeting.endedAt = Date.now();
    if (!meeting.title.trim()) meeting.title = defaultLiveTitle();
    if (activeId === id) activeId = null;
    paused = false;
    bump(meeting);
    emit({ kind: "status", meetingId: id, status: "ended" });
    return this.getMeeting(id);
  },

  async toggleNote(meetingId: string, noteId: string): Promise<void> {
    const meeting = findMeeting(meetingId);
    if (!meeting) return;
    meeting.notes = meeting.notes.map((n) =>
      n.id === noteId ? { ...n, done: !n.done } : n,
    );
    bump(meeting);
  },
};

export function formatDuration(ms: number): string {
  const total = Math.max(0, Math.floor(ms / 1000));
  const m = Math.floor(total / 60)
    .toString()
    .padStart(2, "0");
  const s = (total % 60).toString().padStart(2, "0");
  return `${m}:${s}`;
}

/** Position inside a meeting, e.g. `0:12` or `1:04:09`. */
export function formatOffset(ms: number): string {
  const total = Math.max(0, Math.floor(ms / 1000));
  const h = Math.floor(total / 3600);
  const m = Math.floor((total % 3600) / 60);
  const s = (total % 60).toString().padStart(2, "0");
  return h ? `${h}:${m.toString().padStart(2, "0")}:${s}` : `${m}:${s}`;
}

export function formatMinutes(ms: number): string {
  const mins = Math.round(ms / 60000);
  if (mins < 1) return "<1 min";
  if (mins < 60) return `${mins} min`;
  const h = Math.floor(mins / 60);
  const rest = mins % 60;
  return rest ? `${h} h ${rest} min` : `${h} h`;
}

export function formatClock(ts: number): string {
  return new Date(ts).toLocaleTimeString(undefined, {
    hour: "numeric",
    minute: "2-digit",
  });
}

export function formatDay(ts: number): string {
  const d = new Date(ts);
  const now = new Date();
  const startOfDay = (x: Date) =>
    new Date(x.getFullYear(), x.getMonth(), x.getDate()).getTime();
  const days = Math.round((startOfDay(now) - startOfDay(d)) / 86_400_000);
  if (days === 0) return "Today";
  if (days === 1) return "Yesterday";
  return d.toLocaleDateString(undefined, {
    weekday: "short",
    month: "short",
    day: "numeric",
  });
}

export function formatPlatform(platform: Meeting["platform"]): string {
  return platform === "windows" ? "Windows" : "macOS";
}

export function formatWhen(ts: number): string {
  const d = new Date(ts);
  return d.toLocaleString(undefined, {
    month: "short",
    day: "numeric",
    hour: "numeric",
    minute: "2-digit",
  });
}

export function meetingToMarkdown(meeting: Meeting): string {
  const lines: string[] = [
    `# ${meeting.title}`,
    "",
    `_Started ${formatWhen(meeting.startedAt)}_`,
    "",
  ];

  const groups: Array<[string, Meeting["notes"][number]["type"]]> = [
    ["Questions", "question"],
    ["Decisions", "decision"],
    ["Actions", "action"],
    ["Highlights", "highlight"],
  ];

  for (const [label, type] of groups) {
    const items = meeting.notes.filter((n) => n.type === type);
    if (!items.length) continue;
    lines.push(`## ${label}`, "");
    for (const n of items) {
      const box = type === "action" ? (n.done ? "[x] " : "[ ] ") : "";
      lines.push(`- ${box}${n.content}`);
    }
    lines.push("");
  }

  if (meeting.transcript.length) {
    lines.push("## Transcript", "");
    for (const c of meeting.transcript) {
      const who =
        c.speaker === "you" ? "You" : c.speaker === "others" ? "Others" : "?";
      lines.push(`**${who}:** ${c.text}`);
    }
  }

  return lines.join("\n").trim() + "\n";
}
