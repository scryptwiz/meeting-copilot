use std::sync::Arc;

use tauri::{AppHandle, State};

use crate::models::Meeting;
use crate::session::AppState;

#[tauri::command]
pub fn list_meetings(state: State<'_, Arc<AppState>>) -> Vec<Meeting> {
    state.list_meetings()
}

#[tauri::command]
pub fn start_meeting(app: AppHandle, state: State<'_, Arc<AppState>>) -> Result<Meeting, String> {
    state.start_meeting(app)
}

#[tauri::command]
pub fn pause_meeting(
    id: String,
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
) -> Result<(), String> {
    state.pause_meeting(&id, app)
}

#[tauri::command]
pub fn resume_meeting(
    id: String,
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
) -> Result<(), String> {
    state.resume_meeting(&id, app)
}

#[tauri::command]
pub fn end_meeting(
    id: String,
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
) -> Result<Option<Meeting>, String> {
    state.end_meeting(&id, app)
}

#[tauri::command]
pub fn rename_meeting(
    id: String,
    title: String,
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
) -> Result<Meeting, String> {
    state.rename_meeting(&id, title, app)
}

#[tauri::command]
pub fn toggle_note(
    meeting_id: String,
    note_id: String,
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
) -> Result<(), String> {
    state.toggle_note(&meeting_id, &note_id, app)
}

#[tauri::command]
pub fn capture_status(state: State<'_, Arc<AppState>>) -> Option<crate::audio::CaptureStatus> {
    let inner = state.inner.lock().ok()?;
    inner.capture.as_ref().map(|c| c.status())
}

#[tauri::command]
pub fn whisper_status() -> WhisperStatus {
    WhisperStatus {
        model_available: crate::transcript::model_available(),
        feature_enabled: cfg!(feature = "parakeet"),
    }
}

#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WhisperStatus {
    pub model_available: bool,
    pub feature_enabled: bool,
}
