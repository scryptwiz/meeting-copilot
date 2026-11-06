import { useEffect, useState } from "react";
import { Sidebar } from "./components/Sidebar";
import { sessionApi } from "./data/sessionApi";
import type { Meeting } from "./data/types";
import { DetailView } from "./views/DetailView";
import { HomeView } from "./views/HomeView";
import { LiveView } from "./views/LiveView";
import "./styles/global.css";

type View = { name: "home" } | { name: "meeting"; meetingId: string };

function App() {
  const [view, setView] = useState<View>({ name: "home" });
  const [meetings, setMeetings] = useState<Meeting[]>(() => sessionApi.listMeetings());

  useEffect(() => {
    return sessionApi.subscribe(() => {
      setMeetings(sessionApi.listMeetings());
    });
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
    if (!selected) {
      return (
        <HomeView
          meetings={meetings}
          liveMeeting={liveMeeting}
          onStart={startMeeting}
          onOpen={open}
          onToggleNote={(meetingId, noteId) => sessionApi.toggleNote(meetingId, noteId)}
        />
      );
    }

    const toggleNote = (noteId: string) => sessionApi.toggleNote(selected.id, noteId);

    if (selected.status === "ended") {
      return (
        <DetailView
          key={selected.id}
          meeting={selected}
          onBack={goHome}
          onToggleNote={toggleNote}
        />
      );
    }

    return (
      <LiveView
        meeting={selected}
        onPause={() => sessionApi.pauseMeeting(selected.id)}
        onResume={() => sessionApi.resumeMeeting(selected.id)}
        onEnd={() => sessionApi.endMeeting(selected.id)}
        onToggleNote={toggleNote}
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
