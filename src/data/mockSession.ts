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

export const mockSessionApi = {
  async listMeetings(): Promise<Meeting[]> {
    return meetings
      .map((m) => ({
        ...m,
        transcript: [...m.transcript],
        notes: [...m.notes],
      }))
      .sort((a, b) => b.startedAt - a.startedAt);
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
    emit({
      kind: "audio",
      meetingId: meeting.id,
      micActive: false,
      systemActive: false,
      micLevel: 0,
      systemLevel: 0,
      message: "Browser preview — run the Tauri app for mic + system audio capture",
    });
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
    return {
      ...meeting,
      transcript: [...meeting.transcript],
      notes: [...meeting.notes],
    };
  },

  async toggleNote(meetingId: string, noteId: string): Promise<void> {
    const meeting = findMeeting(meetingId);
    if (!meeting) return;
    meeting.notes = meeting.notes.map((n) =>
      n.id === noteId ? { ...n, done: !n.done } : n,
    );
    bump(meeting);
  },

  async renameMeeting(id: string, title: string): Promise<Meeting> {
    const meeting = findMeeting(id);
    if (!meeting) throw new Error("meeting not found");
    const trimmed = title.trim();
    if (!trimmed) throw new Error("title cannot be empty");
    meeting.title = trimmed.slice(0, 120);
    bump(meeting);
    return {
      ...meeting,
      transcript: [...meeting.transcript],
      notes: [...meeting.notes],
    };
  },

  async whisperStatus(): Promise<{ modelAvailable: boolean; featureEnabled: boolean }> {
    return { modelAvailable: false, featureEnabled: false };
  },
};
