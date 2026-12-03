import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import type { Meeting, SessionEvent } from "./types";

type Listener = (event: SessionEvent) => void;

let meetingsCache: Meeting[] = [];
let unlisten: UnlistenFn | null = null;
const listeners = new Set<Listener>();

function emitLocal(event: SessionEvent) {
  if (event.kind === "meeting") {
    const idx = meetingsCache.findIndex((m) => m.id === event.meeting.id);
    if (idx >= 0) meetingsCache[idx] = event.meeting;
    else meetingsCache = [event.meeting, ...meetingsCache];
    meetingsCache = [...meetingsCache].sort((a, b) => b.startedAt - a.startedAt);
  }
  listeners.forEach((l) => l(event));
}

async function ensureEvents() {
  if (unlisten) return;
  unlisten = await listen<SessionEvent>("session://event", (e) => {
    emitLocal(e.payload);
  });
}

export const tauriSessionApi = {
  async listMeetings(): Promise<Meeting[]> {
    await ensureEvents();
    meetingsCache = await invoke<Meeting[]>("list_meetings");
    return meetingsCache.map((m) => ({
      ...m,
      transcript: [...m.transcript],
      notes: [...m.notes],
    }));
  },

  subscribe(listener: Listener): () => void {
    listeners.add(listener);
    void ensureEvents();
    return () => listeners.delete(listener);
  },

  async startMeeting(): Promise<Meeting> {
    await ensureEvents();
    const meeting = await invoke<Meeting>("start_meeting");
    emitLocal({ kind: "meeting", meeting });
    return meeting;
  },

  async pauseMeeting(id: string): Promise<void> {
    await invoke("pause_meeting", { id });
  },

  async resumeMeeting(id: string): Promise<void> {
    await invoke("resume_meeting", { id });
  },

  async endMeeting(id: string): Promise<Meeting | undefined> {
    const ended = await invoke<Meeting | null>("end_meeting", { id });
    return ended ?? undefined;
  },

  async toggleNote(meetingId: string, noteId: string): Promise<void> {
    await invoke("toggle_note", { meetingId, noteId });
  },

  async renameMeeting(id: string, title: string): Promise<Meeting> {
    const meeting = await invoke<Meeting>("rename_meeting", { id, title });
    emitLocal({ kind: "meeting", meeting });
    return meeting;
  },

  async whisperStatus(): Promise<{ modelAvailable: boolean; featureEnabled: boolean }> {
    return invoke("whisper_status");
  },
};
