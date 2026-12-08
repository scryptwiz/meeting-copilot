use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Speaker {
    You,
    Others,
    Unknown,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum NoteType {
    Question,
    Decision,
    Action,
    Highlight,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum MeetingStatus {
    Live,
    Paused,
    Ended,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Platform {
    Macos,
    Windows,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TranscriptChunk {
    pub id: String,
    pub t_start: f64,
    pub t_end: f64,
    pub speaker: Speaker,
    pub text: String,
    /// True while a rough draft is on screen; cleared after the refine pass.
    #[serde(default)]
    pub provisional: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Note {
    pub id: String,
    #[serde(rename = "type")]
    pub note_type: NoteType,
    pub content: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub source_chunk_id: Option<String>,
    pub created_at: i64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub done: Option<bool>,
    /// Who the note belongs to — used especially for action items.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub owner: Option<Speaker>,
    /// Display label: "You", "Others", or a real name later.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub owner_label: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Meeting {
    pub id: String,
    pub title: String,
    pub started_at: i64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ended_at: Option<i64>,
    pub status: MeetingStatus,
    pub platform: Platform,
    pub transcript: Vec<TranscriptChunk>,
    pub notes: Vec<Note>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum SessionEvent {
    #[serde(rename_all = "camelCase")]
    Meeting { meeting: Meeting },
    #[serde(rename_all = "camelCase")]
    Chunk {
        meeting_id: String,
        chunk: TranscriptChunk,
    },
    /// Same chunk id, updated wording after the delayed refine pass.
    #[serde(rename_all = "camelCase")]
    ChunkRevised {
        meeting_id: String,
        chunk: TranscriptChunk,
    },
    #[serde(rename_all = "camelCase")]
    Note { meeting_id: String, note: Note },
    #[serde(rename_all = "camelCase")]
    Status {
        meeting_id: String,
        status: MeetingStatus,
    },
    #[serde(rename_all = "camelCase")]
    Audio {
        meeting_id: String,
        mic_active: bool,
        system_active: bool,
        mic_level: f32,
        system_level: f32,
        message: String,
    },
}

pub fn now_ms() -> i64 {
    use std::time::{SystemTime, UNIX_EPOCH};
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

pub fn new_id(prefix: &str) -> String {
    format!("{prefix}_{}", &uuid::Uuid::new_v4().simple().to_string()[..8])
}

pub fn default_live_title() -> String {
    let hour = {
        use std::time::{SystemTime, UNIX_EPOCH};
        let secs = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        // Rough local hour approximation is fine for a default title;
        // the frontend can rename later.
        ((secs / 3600) % 24) as u32
    };
    if hour < 12 {
        "Morning meeting".into()
    } else if hour < 17 {
        "Afternoon meeting".into()
    } else {
        "Evening meeting".into()
    }
}

pub fn current_platform() -> Platform {
    if cfg!(target_os = "windows") {
        Platform::Windows
    } else {
        Platform::Macos
    }
}
