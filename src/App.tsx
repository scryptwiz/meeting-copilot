import { useEffect, useState } from "react";
import { Sidebar } from "./components/Sidebar";
import { sessionApi } from "./data/sessionApi";
import type { AudioStatus, Meeting, SessionEvent } from "./data/types";
import { DetailView } from "./views/DetailView";
import { HomeView } from "./views/HomeView";
import { LiveView } from "./views/LiveView";
import "./styles/global.css";

type View = { name: "home" } | { name: "meeting"; meetingId: string };

function App() {
  const [view, setView] = useState<View>({ name: "home" });
  const [meetings, setMeetings] = useState<Meeting[]>([]);
  const [audio, setAudio] = useState<AudioStatus | null>(null);
  const [ready, setReady] = useState(false);
  const [whisperReady, setWhisperReady] = useState(false);

  useEffect(() => {
    let cancelled = false;

    async function boot() {
      const [list, whisper] = await Promise.all([
        sessionApi.listMeetings(),
        sessionApi.whisperStatus(),
      ]);
      if (!cancelled) {
        setMeetings(list);
        setWhisperReady(whisper.featureEnabled && whisper.modelAvailable);
        setReady(true);
      }
    }

    void boot();

    const unsub = sessionApi.subscribe((event: SessionEvent) => {
      if (event.kind === "audio") {
        setAudio({
          meetingId: event.meetingId,
          micActive: event.micActive,
          systemActive: event.systemActive,
          micLevel: event.micLevel,
          systemLevel: event.systemLevel,
          message: event.message,
        });
      }
      void sessionApi.listMeetings().then((list) => {
        if (!cancelled) setMeetings(list);
      });
    });

    return () => {
      cancelled = true;
      unsub();
    };
  }, []);

  const liveMeeting = meetings.find((m) => m.status !== "ended");
  const selected =
    view.name === "meeting" ? meetings.find((m) => m.id === view.meetingId) : undefined;

  const goHome = () => setView({ name: "home" });
  const open = (id: string) => setView({ name: "meeting", meetingId: id });

  async function startMeeting() {
    const meeting = await sessionApi.startMeeting();
    open(meeting.id);
  }

  function renderMain() {
    if (!ready) {
      return (
        <div className="scroll">
          <div className="doc">
            <p className="empty">Loading meetings…</p>
          </div>
        </div>
      );
    }

    if (!selected) {
      return (
        <HomeView
          meetings={meetings}
          liveMeeting={liveMeeting}
          whisperReady={whisperReady}
          onStart={startMeeting}
          onOpen={open}
          onToggleNote={(meetingId, noteId) => sessionApi.toggleNote(meetingId, noteId)}
        />
      );
    }

    const toggleNote = (noteId: string) => sessionApi.toggleNote(selected.id, noteId);
    const rename = async (title: string) => {
      await sessionApi.renameMeeting(selected.id, title);
    };

    if (selected.status === "ended") {
      return (
        <DetailView
          key={selected.id}
          meeting={selected}
          onBack={goHome}
          onToggleNote={toggleNote}
          onRename={rename}
        />
      );
    }

    return (
      <LiveView
        meeting={selected}
        audio={audio?.meetingId === selected.id ? audio : null}
        onPause={() => sessionApi.pauseMeeting(selected.id)}
        onResume={() => sessionApi.resumeMeeting(selected.id)}
        onEnd={() => sessionApi.endMeeting(selected.id)}
        onToggleNote={toggleNote}
        onRename={rename}
      />
    );
  }

  return (
    <div className="app">
      <Sidebar
        meetings={meetings}
        liveMeeting={liveMeeting}
        selectedId={selected?.id ?? null}
        isHome={!selected}
        onHome={goHome}
        onNew={startMeeting}
        onOpen={open}
      />
      <main className="main">{renderMain()}</main>
    </div>
  );
}

export default App;
