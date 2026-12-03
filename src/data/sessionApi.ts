/**
 * Session adapter.
 * Uses Tauri Rust commands when running inside the desktop app,
 * and a browser mock when previewing with Vite alone.
 */
import type { Meeting, SessionEvent } from "./types";
import { mockSessionApi } from "./mockSession";
import { tauriSessionApi } from "./tauriSession";

type Listener = (event: SessionEvent) => void;

function isTauri(): boolean {
  return typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;
}

const backend = isTauri() ? tauriSessionApi : mockSessionApi;

export const sessionApi = {
  listMeetings(): Promise<Meeting[]> {
    return backend.listMeetings();
  },

  subscribe(listener: Listener): () => void {
    return backend.subscribe(listener);
  },

  startMeeting(): Promise<Meeting> {
    return backend.startMeeting();
  },

  pauseMeeting(id: string): Promise<void> {
    return backend.pauseMeeting(id);
  },

  resumeMeeting(id: string): Promise<void> {
    return backend.resumeMeeting(id);
  },

  endMeeting(id: string): Promise<Meeting | undefined> {
    return backend.endMeeting(id);
  },

  toggleNote(meetingId: string, noteId: string): Promise<void> {
    return backend.toggleNote(meetingId, noteId);
  },

  renameMeeting(id: string, title: string): Promise<Meeting> {
    return backend.renameMeeting(id, title);
  },

  whisperStatus(): Promise<{ modelAvailable: boolean; featureEnabled: boolean }> {
    return backend.whisperStatus();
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
    ["Highlights", "highlight"],
  ];

  for (const [label, type] of groups) {
    const items = meeting.notes.filter((n) => n.type === type);
    if (!items.length) continue;
    lines.push(`## ${label}`, "");
    for (const n of items) {
      lines.push(`- ${n.content}`);
    }
    lines.push("");
  }

  const actions = meeting.notes.filter((n) => n.type === "action");
  if (actions.length) {
    lines.push("## Action items", "");
    const byOwner = new Map<string, typeof actions>();
    for (const n of actions) {
      const label = n.ownerLabel ?? (n.owner === "you" ? "You" : "Others");
      const list = byOwner.get(label) ?? [];
      list.push(n);
      byOwner.set(label, list);
    }
    // Prefer You first, then Others, then any named owners.
    const order = [
      ...[...byOwner.keys()].filter((k) => k === "You"),
      ...[...byOwner.keys()].filter((k) => k !== "You").sort(),
    ];
    for (const owner of order) {
      const items = byOwner.get(owner) ?? [];
      lines.push(`### ${owner}`, "");
      for (const n of items) {
        lines.push(`- ${n.done ? "[x]" : "[ ]"} ${n.content}`);
      }
      lines.push("");
    }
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
