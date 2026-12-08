use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

use crossbeam_channel::{unbounded, Sender};
use tauri::{AppHandle, Emitter};

use crate::audio::{AudioCapture, AudioSegment};
use crate::models::{
    current_platform, default_live_title, new_id, now_ms, Meeting, MeetingStatus, Note, NoteType,
    Platform, SessionEvent, Speaker, TranscriptChunk,
};
use crate::notes::notes_from_chunk;
use crate::transcript::{refine_utterance, transcribe_segment};
use crate::utterance::{AssembleResult, AssembledUtterance, UtteranceAssembler};

pub struct AppState {
    pub inner: Mutex<SessionInner>,
}

pub struct SessionInner {
    pub meetings: Vec<Meeting>,
    pub active_id: Option<String>,
    pub capture: Option<AudioCapture>,
    pub segment_tx: Option<Sender<AudioSegment>>,
    pub simulate: bool,
    stop_sim: Option<Sender<()>>,
    stop_audio_pump: Option<Sender<()>>,
}

impl Default for SessionInner {
    fn default() -> Self {
        Self {
            meetings: seed_meetings(),
            active_id: None,
            capture: None,
            segment_tx: None,
            // Scripted transcript is off by default when a Whisper model is present.
            // Force it with MEETING_COPILOT_SIMULATE=1.
            simulate: std::env::var("MEETING_COPILOT_SIMULATE")
                .map(|v| v != "0" && !v.eq_ignore_ascii_case("false"))
                .unwrap_or(!crate::transcript::model_available()),
            stop_sim: None,
            stop_audio_pump: None,
        }
    }
}

impl AppState {
    pub fn list_meetings(&self) -> Vec<Meeting> {
        let inner = self.inner.lock().expect("session lock");
        let mut meetings = inner.meetings.clone();
        meetings.sort_by(|a, b| b.started_at.cmp(&a.started_at));
        meetings
    }

    pub fn start_meeting(self: &Arc<Self>, app: AppHandle) -> Result<Meeting, String> {
        {
            let inner = self.inner.lock().expect("session lock");
            if let Some(id) = inner.active_id.clone() {
                drop(inner);
                let _ = self.end_meeting(&id, app.clone());
            }
        }

        let meeting = Meeting {
            id: new_id("mtg"),
            title: default_live_title(),
            started_at: now_ms(),
            ended_at: None,
            status: MeetingStatus::Live,
            platform: current_platform(),
            transcript: Vec::new(),
            notes: Vec::new(),
        };

        let (segment_tx, segment_rx) = unbounded::<AudioSegment>();
        let capture_result = AudioCapture::start(segment_tx.clone());
        let (capture, audio_event) = match capture_result {
            Ok(capture) => {
                let status = capture.status();
                let event = SessionEvent::Audio {
                    meeting_id: meeting.id.clone(),
                    mic_active: status.mic_active,
                    system_active: status.system_active,
                    mic_level: status.mic_level,
                    system_level: status.system_level,
                    message: status.message.clone(),
                };
                (Some(capture), Some(event))
            }
            Err(err) => {
                let event = SessionEvent::Audio {
                    meeting_id: meeting.id.clone(),
                    mic_active: false,
                    system_active: false,
                    mic_level: 0.0,
                    system_level: 0.0,
                    message: format!("Audio capture failed: {err}"),
                };
                (None, Some(event))
            }
        };

        let (stop_audio_tx, stop_audio_rx) = unbounded::<()>();
        let app_audio = app.clone();
        let meeting_id_audio = meeting.id.clone();
        let state_audio = Arc::clone(self);
        thread::spawn(move || {
            let mut assembler = UtteranceAssembler::default();
            loop {
            if stop_audio_rx.try_recv().is_ok() {
                for ready in assembler.flush_all() {
                    publish_and_refine(&state_audio, &app_audio, &meeting_id_audio, ready);
                }
                break;
            }
            match segment_rx.recv_timeout(Duration::from_millis(250)) {
                Ok(segment) => {
                    let samples = segment.samples.clone();
                    if let Some(chunk) = transcribe_segment(&segment) {
                        match assembler.push(chunk, samples) {
                            AssembleResult::Hold => {}
                            AssembleResult::Ready(ready) => {
                                publish_and_refine(
                                    &state_audio,
                                    &app_audio,
                                    &meeting_id_audio,
                                    ready,
                                );
                            }
                        }
                    }
                }
                Err(crossbeam_channel::RecvTimeoutError::Timeout) => {
                    for ready in assembler.poll_timeouts() {
                        publish_and_refine(&state_audio, &app_audio, &meeting_id_audio, ready);
                    }
                    if let Ok(guard) = state_audio.inner.lock() {
                        if let Some(capture) = &guard.capture {
                            let status = capture.status();
                            let _ = app_audio.emit(
                                "session://event",
                                SessionEvent::Audio {
                                    meeting_id: meeting_id_audio.clone(),
                                    mic_active: status.mic_active,
                                    system_active: status.system_active,
                                    mic_level: status.mic_level,
                                    system_level: status.system_level,
                                    message: status.message,
                                },
                            );
                        }
                    }
                }
                Err(crossbeam_channel::RecvTimeoutError::Disconnected) => {
                    for ready in assembler.flush_all() {
                        publish_and_refine(&state_audio, &app_audio, &meeting_id_audio, ready);
                    }
                    break;
                }
            }
            }
        });

        let mut stop_sim = None;
        let simulate = {
            let inner = self.inner.lock().expect("session lock");
            inner.simulate
        };
        if simulate {
            let (tx, rx) = unbounded::<()>();
            stop_sim = Some(tx);
            let app_sim = app.clone();
            let meeting_id = meeting.id.clone();
            let state_sim = Arc::clone(self);
            thread::spawn(move || run_simulator(app_sim, state_sim, meeting_id, rx));
        }

        {
            let mut inner = self.inner.lock().expect("session lock");
            inner.meetings.insert(0, meeting.clone());
            inner.active_id = Some(meeting.id.clone());
            inner.capture = capture;
            inner.segment_tx = Some(segment_tx);
            inner.stop_sim = stop_sim;
            inner.stop_audio_pump = Some(stop_audio_tx);
        }

        let _ = app.emit(
            "session://event",
            SessionEvent::Meeting {
                meeting: meeting.clone(),
            },
        );
        let _ = app.emit(
            "session://event",
            SessionEvent::Status {
                meeting_id: meeting.id.clone(),
                status: MeetingStatus::Live,
            },
        );
        if let Some(event) = audio_event {
            let _ = app.emit("session://event", event);
        }

        Ok(meeting)
    }

    pub fn pause_meeting(&self, id: &str, app: AppHandle) -> Result<(), String> {
        let mut inner = self.inner.lock().expect("session lock");
        {
            let meeting = inner
                .find_mut(id)
                .ok_or_else(|| "meeting not found".to_string())?;
            if meeting.status != MeetingStatus::Live {
                return Ok(());
            }
            meeting.status = MeetingStatus::Paused;
        }
        if let Some(capture) = &inner.capture {
            capture.pause();
        }
        let snapshot = inner
            .find_mut(id)
            .map(|m| m.clone())
            .ok_or_else(|| "meeting not found".to_string())?;
        let _ = app.emit(
            "session://event",
            SessionEvent::Meeting { meeting: snapshot },
        );
        let _ = app.emit(
            "session://event",
            SessionEvent::Status {
                meeting_id: id.to_string(),
                status: MeetingStatus::Paused,
            },
        );
        Ok(())
    }

    pub fn resume_meeting(&self, id: &str, app: AppHandle) -> Result<(), String> {
        let mut inner = self.inner.lock().expect("session lock");
        {
            let meeting = inner
                .find_mut(id)
                .ok_or_else(|| "meeting not found".to_string())?;
            if meeting.status != MeetingStatus::Paused {
                return Ok(());
            }
            meeting.status = MeetingStatus::Live;
        }
        if let Some(capture) = &inner.capture {
            capture.resume();
        }
        let snapshot = inner
            .find_mut(id)
            .map(|m| m.clone())
            .ok_or_else(|| "meeting not found".to_string())?;
        let _ = app.emit(
            "session://event",
            SessionEvent::Meeting { meeting: snapshot },
        );
        let _ = app.emit(
            "session://event",
            SessionEvent::Status {
                meeting_id: id.to_string(),
                status: MeetingStatus::Live,
            },
        );
        Ok(())
    }

    pub fn end_meeting(&self, id: &str, app: AppHandle) -> Result<Option<Meeting>, String> {
        let mut inner = self.inner.lock().expect("session lock");
        if let Some(stop) = inner.stop_sim.take() {
            let _ = stop.send(());
        }
        if let Some(stop) = inner.stop_audio_pump.take() {
            let _ = stop.send(());
        }
        inner.capture = None;
        inner.segment_tx = None;

        if inner.active_id.as_deref() == Some(id) {
            inner.active_id = None;
        }

        let snapshot = {
            let meeting = match inner.find_mut(id) {
                Some(m) => m,
                None => return Ok(None),
            };
            meeting.status = MeetingStatus::Ended;
            meeting.ended_at = Some(now_ms());
            if meeting.title.trim().is_empty() {
                meeting.title = default_live_title();
            }
            meeting.clone()
        };
        let _ = app.emit(
            "session://event",
            SessionEvent::Meeting {
                meeting: snapshot.clone(),
            },
        );
        let _ = app.emit(
            "session://event",
            SessionEvent::Status {
                meeting_id: id.to_string(),
                status: MeetingStatus::Ended,
            },
        );
        Ok(Some(snapshot))
    }

    pub fn rename_meeting(
        &self,
        id: &str,
        title: String,
        app: AppHandle,
    ) -> Result<Meeting, String> {
        let trimmed = title.trim();
        if trimmed.is_empty() {
            return Err("title cannot be empty".into());
        }
        if trimmed.chars().count() > 120 {
            return Err("title is too long".into());
        }
        let mut inner = self.inner.lock().expect("session lock");
        let meeting = inner
            .find_mut(id)
            .ok_or_else(|| "meeting not found".to_string())?;
        meeting.title = trimmed.to_string();
        let snapshot = meeting.clone();
        let _ = app.emit(
            "session://event",
            SessionEvent::Meeting {
                meeting: snapshot.clone(),
            },
        );
        Ok(snapshot)
    }

    pub fn toggle_note(
        &self,
        meeting_id: &str,
        note_id: &str,
        app: AppHandle,
    ) -> Result<(), String> {
        let mut inner = self.inner.lock().expect("session lock");
        let meeting = inner
            .find_mut(meeting_id)
            .ok_or_else(|| "meeting not found".to_string())?;
        for note in &mut meeting.notes {
            if note.id == note_id {
                let done = note.done.unwrap_or(false);
                note.done = Some(!done);
                break;
            }
        }
        let snapshot = meeting.clone();
        let _ = app.emit(
            "session://event",
            SessionEvent::Meeting { meeting: snapshot },
        );
        Ok(())
    }
}

/// Publish the rough draft immediately, then refine the same line a moment later.
fn publish_and_refine(
    state: &Arc<AppState>,
    app: &AppHandle,
    meeting_id: &str,
    ready: AssembledUtterance,
) {
    let AssembledUtterance { chunk, samples } = ready;
    publish_chunk(state, app, meeting_id, chunk.clone());

    let state = Arc::clone(state);
    let app = app.clone();
    let meeting_id = meeting_id.to_string();
    let chunk_id = chunk.id.clone();
    let speaker = chunk.speaker.clone();
    let t_start = chunk.t_start;
    let t_end = chunk.t_end;
    let draft = chunk.text.clone();

    thread::spawn(move || {
        // Let the draft sit on screen briefly — same feel as WhisperFlow / Claude.
        thread::sleep(Duration::from_millis(2_200));
        let Some(refined) = refine_utterance(&samples, &speaker, t_start, t_end, &draft) else {
            finalize_provisional(&state, &app, &meeting_id, &chunk_id);
            return;
        };
        revise_chunk(&state, &app, &meeting_id, &chunk_id, refined);
    });
}

fn publish_chunk(
    state: &AppState,
    app: &AppHandle,
    meeting_id: &str,
    chunk: TranscriptChunk,
) {
    if let Ok(mut guard) = state.inner.lock() {
        if let Some(m) = guard.find_mut(meeting_id) {
            // Live + final flush after end/pause are all valid.
            m.transcript.push(chunk.clone());
            let notes = notes_from_chunk(&chunk);
            for note in &notes {
                m.notes.push(note.clone());
            }
            let meeting_snapshot = m.clone();
            let _ = app.emit(
                "session://event",
                SessionEvent::Meeting {
                    meeting: meeting_snapshot,
                },
            );
            let _ = app.emit(
                "session://event",
                SessionEvent::Chunk {
                    meeting_id: meeting_id.to_string(),
                    chunk,
                },
            );
            for note in notes {
                let _ = app.emit(
                    "session://event",
                    SessionEvent::Note {
                        meeting_id: meeting_id.to_string(),
                        note,
                    },
                );
            }
        }
    }
}

fn finalize_provisional(
    state: &AppState,
    app: &AppHandle,
    meeting_id: &str,
    chunk_id: &str,
) {
    if let Ok(mut guard) = state.inner.lock() {
        if let Some(m) = guard.find_mut(meeting_id) {
            if let Some(chunk) = m.transcript.iter_mut().find(|c| c.id == chunk_id) {
                if !chunk.provisional {
                    return;
                }
                chunk.provisional = false;
                let updated = chunk.clone();
                let snapshot = m.clone();
                let _ = app.emit(
                    "session://event",
                    SessionEvent::Meeting { meeting: snapshot },
                );
                let _ = app.emit(
                    "session://event",
                    SessionEvent::ChunkRevised {
                        meeting_id: meeting_id.to_string(),
                        chunk: updated,
                    },
                );
            }
        }
    }
}

fn revise_chunk(
    state: &AppState,
    app: &AppHandle,
    meeting_id: &str,
    chunk_id: &str,
    new_text: String,
) {
    if let Ok(mut guard) = state.inner.lock() {
        if let Some(m) = guard.find_mut(meeting_id) {
            let Some(idx) = m.transcript.iter().position(|c| c.id == chunk_id) else {
                return;
            };
            m.transcript[idx].text = new_text;
            m.transcript[idx].provisional = false;
            let updated = m.transcript[idx].clone();

            // Rebuild notes that came from this line so actions track the refined wording.
            m.notes.retain(|n| n.source_chunk_id.as_deref() != Some(chunk_id));
            let notes = notes_from_chunk(&updated);
            for note in &notes {
                m.notes.push(note.clone());
            }

            let snapshot = m.clone();
            let _ = app.emit(
                "session://event",
                SessionEvent::Meeting { meeting: snapshot },
            );
            let _ = app.emit(
                "session://event",
                SessionEvent::ChunkRevised {
                    meeting_id: meeting_id.to_string(),
                    chunk: updated,
                },
            );
            for note in notes {
                let _ = app.emit(
                    "session://event",
                    SessionEvent::Note {
                        meeting_id: meeting_id.to_string(),
                        note,
                    },
                );
            }
        }
    }
}

impl SessionInner {
    fn find_mut(&mut self, id: &str) -> Option<&mut Meeting> {
        self.meetings.iter_mut().find(|m| m.id == id)
    }
}

fn run_simulator(
    app: AppHandle,
    state: Arc<AppState>,
    meeting_id: String,
    stop: crossbeam_channel::Receiver<()>,
) {
    let start = std::time::Instant::now();
    for step in live_script() {
        let target = Duration::from_millis(step.at_ms);
        loop {
            if stop.try_recv().is_ok() {
                return;
            }
            let now = start.elapsed();
            if now >= target {
                break;
            }
            let wait = (target - now).min(Duration::from_millis(50));
            if stop.recv_timeout(wait).is_ok() {
                return;
            }
        }

        let mut guard = match state.inner.lock() {
            Ok(g) => g,
            Err(_) => return,
        };
        let meeting = match guard.find_mut(&meeting_id) {
            Some(m) if m.status == MeetingStatus::Live => m,
            _ => return,
        };

        match step.kind {
            SimKind::Chunk {
                t_start,
                t_end,
                speaker,
                text,
            } => {
                let chunk = TranscriptChunk {
                    id: new_id("chk"),
                    t_start,
                    t_end,
                    speaker,
                    text: text.to_string(),
                    provisional: false,
                };
                meeting.transcript.push(chunk.clone());
                let snapshot = meeting.clone();
                drop(guard);
                let _ = app.emit(
                    "session://event",
                    SessionEvent::Meeting { meeting: snapshot },
                );
                let _ = app.emit(
                    "session://event",
                    SessionEvent::Chunk {
                        meeting_id: meeting_id.clone(),
                        chunk,
                    },
                );
            }
            SimKind::Note {
                note_type,
                content,
            } => {
                let (owner, owner_label) = match note_type {
                    NoteType::Highlight | NoteType::Action => {
                        (Some(Speaker::You), Some("You".into()))
                    }
                    _ => (Some(Speaker::Others), Some("Others".into())),
                };
                let note = Note {
                    id: new_id("note"),
                    note_type,
                    content: content.to_string(),
                    source_chunk_id: None,
                    created_at: now_ms(),
                    done: if matches!(note_type, NoteType::Action) {
                        Some(false)
                    } else {
                        None
                    },
                    owner,
                    owner_label,
                };
                meeting.notes.push(note.clone());
                let snapshot = meeting.clone();
                drop(guard);
                let _ = app.emit(
                    "session://event",
                    SessionEvent::Meeting { meeting: snapshot },
                );
                let _ = app.emit(
                    "session://event",
                    SessionEvent::Note {
                        meeting_id: meeting_id.clone(),
                        note,
                    },
                );
            }
        }
    }
}

struct SimStep {
    at_ms: u64,
    kind: SimKind,
}

enum SimKind {
    Chunk {
        t_start: f64,
        t_end: f64,
        speaker: Speaker,
        text: &'static str,
    },
    Note {
        note_type: NoteType,
        content: &'static str,
    },
}

fn live_script() -> Vec<SimStep> {
    vec![
        SimStep {
            at_ms: 1200,
            kind: SimKind::Chunk {
                t_start: 1.0,
                t_end: 6.0,
                speaker: Speaker::Others,
                text: "Thanks for joining. What's the goal for today?",
            },
        },
        SimStep {
            at_ms: 1400,
            kind: SimKind::Note {
                note_type: NoteType::Question,
                content: "What's the goal for today?",
            },
        },
        SimStep {
            at_ms: 4200,
            kind: SimKind::Chunk {
                t_start: 7.0,
                t_end: 14.0,
                speaker: Speaker::You,
                text: "I want us to lock the capture approach for Mac and Windows.",
            },
        },
        SimStep {
            at_ms: 4500,
            kind: SimKind::Note {
                note_type: NoteType::Highlight,
                content: "Lock capture approach for Mac and Windows",
            },
        },
        SimStep {
            at_ms: 7800,
            kind: SimKind::Chunk {
                t_start: 18.0,
                t_end: 26.0,
                speaker: Speaker::Others,
                text: "Should we support mobile in the first release?",
            },
        },
        SimStep {
            at_ms: 8000,
            kind: SimKind::Note {
                note_type: NoteType::Question,
                content: "Should we support mobile in the first release?",
            },
        },
        SimStep {
            at_ms: 11000,
            kind: SimKind::Chunk {
                t_start: 28.0,
                t_end: 36.0,
                speaker: Speaker::You,
                text: "No, desktop only. I'll draft the mic plus loopback plan.",
            },
        },
        SimStep {
            at_ms: 11200,
            kind: SimKind::Note {
                note_type: NoteType::Decision,
                content: "v1 is desktop only on macOS and Windows",
            },
        },
        SimStep {
            at_ms: 11400,
            kind: SimKind::Note {
                note_type: NoteType::Action,
                content: "Draft mic + loopback capture plan (you)",
            },
        },
        SimStep {
            at_ms: 15000,
            kind: SimKind::Chunk {
                t_start: 40.0,
                t_end: 48.0,
                speaker: Speaker::Others,
                text: "Great. We decided local Whisper is the transcription path.",
            },
        },
        SimStep {
            at_ms: 15200,
            kind: SimKind::Note {
                note_type: NoteType::Decision,
                content: "Use local Whisper for transcription",
            },
        },
        SimStep {
            at_ms: 19000,
            kind: SimKind::Chunk {
                t_start: 52.0,
                t_end: 60.0,
                speaker: Speaker::Others,
                text: "Any open questions before we wrap?",
            },
        },
        SimStep {
            at_ms: 19200,
            kind: SimKind::Note {
                note_type: NoteType::Question,
                content: "Any open questions before we wrap?",
            },
        },
    ]
}

fn seed_meetings() -> Vec<Meeting> {
    let day_ago = now_ms() - 1000 * 60 * 60 * 26;
    let three_days_ago = now_ms() - 1000 * 60 * 60 * 72;

    vec![
        Meeting {
            id: "mtg_seed_1".into(),
            title: "Product sync".into(),
            started_at: day_ago,
            ended_at: Some(day_ago + 1000 * 60 * 32),
            status: MeetingStatus::Ended,
            platform: Platform::Macos,
            transcript: vec![
                TranscriptChunk {
                    id: "c1".into(),
                    t_start: 12.0,
                    t_end: 18.0,
                    speaker: Speaker::Others,
                    text: "Can we ship the notes export this week?".into(),
                    provisional: false,
                },
                TranscriptChunk {
                    id: "c2".into(),
                    t_start: 19.0,
                    t_end: 28.0,
                    speaker: Speaker::You,
                    text: "Yes, I'll take the Markdown export and aim for Thursday.".into(),
                    provisional: false,
                },
                TranscriptChunk {
                    id: "c3".into(),
                    t_start: 40.0,
                    t_end: 48.0,
                    speaker: Speaker::Others,
                    text: "We decided to keep everything local first for v1.".into(),
                    provisional: false,
                },
            ],
            notes: vec![
                Note {
                    id: "n1".into(),
                    note_type: NoteType::Question,
                    content: "Can we ship the notes export this week?".into(),
                    source_chunk_id: Some("c1".into()),
                    created_at: day_ago + 12000,
                    done: None,
                    owner: Some(Speaker::Others),
                    owner_label: Some("Others".into()),
                },
                Note {
                    id: "n2".into(),
                    note_type: NoteType::Action,
                    content: "Ship Markdown export by Thursday".into(),
                    source_chunk_id: Some("c2".into()),
                    created_at: day_ago + 19000,
                    done: Some(false),
                    owner: Some(Speaker::You),
                    owner_label: Some("You".into()),
                },
                Note {
                    id: "n3".into(),
                    note_type: NoteType::Decision,
                    content: "Keep v1 fully local first, no cloud sync".into(),
                    source_chunk_id: Some("c3".into()),
                    created_at: day_ago + 40000,
                    done: None,
                    owner: Some(Speaker::Others),
                    owner_label: Some("Others".into()),
                },
            ],
        },
        Meeting {
            id: "mtg_seed_2".into(),
            title: "Design critique".into(),
            started_at: three_days_ago,
            ended_at: Some(three_days_ago + 1000 * 60 * 48),
            status: MeetingStatus::Ended,
            platform: Platform::Windows,
            transcript: vec![
                TranscriptChunk {
                    id: "c4".into(),
                    t_start: 5.0,
                    t_end: 14.0,
                    speaker: Speaker::Others,
                    text: "What should the live view prioritize?".into(),
                    provisional: false,
                },
                TranscriptChunk {
                    id: "c5".into(),
                    t_start: 15.0,
                    t_end: 26.0,
                    speaker: Speaker::You,
                    text: "Questions and actions first. Transcript as a secondary pane.".into(),
                    provisional: false,
                },
            ],
            notes: vec![
                Note {
                    id: "n4".into(),
                    note_type: NoteType::Question,
                    content: "What should the live view prioritize?".into(),
                    source_chunk_id: Some("c4".into()),
                    created_at: three_days_ago + 5000,
                    done: None,
                    owner: Some(Speaker::Others),
                    owner_label: Some("Others".into()),
                },
                Note {
                    id: "n5".into(),
                    note_type: NoteType::Decision,
                    content: "Live view prioritizes questions and actions over raw transcript"
                        .into(),
                    source_chunk_id: Some("c5".into()),
                    created_at: three_days_ago + 15000,
                    done: None,
                    owner: Some(Speaker::You),
                    owner_label: Some("You".into()),
                },
                Note {
                    id: "n6".into(),
                    note_type: NoteType::Highlight,
                    content: "Questions and actions first, transcript secondary".into(),
                    source_chunk_id: Some("c5".into()),
                    created_at: three_days_ago + 16000,
                    done: None,
                    owner: Some(Speaker::You),
                    owner_label: Some("You".into()),
                },
            ],
        },
    ]
}
