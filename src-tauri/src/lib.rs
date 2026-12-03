mod audio;
mod commands;
mod dictionary;
mod models;
mod notes;
mod session;
mod transcript;
mod utterance;

use std::sync::{Arc, Mutex};

use session::{AppState, SessionInner};

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let state = Arc::new(AppState {
        inner: Mutex::new(SessionInner::default()),
    });

    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .manage(state)
        .invoke_handler(tauri::generate_handler![
            commands::list_meetings,
            commands::start_meeting,
            commands::pause_meeting,
            commands::resume_meeting,
            commands::end_meeting,
            commands::rename_meeting,
            commands::toggle_note,
            commands::capture_status,
            commands::whisper_status,
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
