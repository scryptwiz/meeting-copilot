use crate::models::{new_id, now_ms, Note, NoteType, Speaker, TranscriptChunk};
use crate::utterance::is_stall_text;

/// Lightweight rule-based note extraction until a local LLM is wired in.
pub fn notes_from_chunk(chunk: &TranscriptChunk) -> Vec<Note> {
    let text = chunk.text.trim();
    if is_junk(text) || is_stall_text(text) {
        return Vec::new();
    }

    let mut notes = Vec::new();
    let lower = text.to_lowercase();
    let (owner, owner_label) = owner_from_speaker(&chunk.speaker);

    if text.ends_with('?') {
        notes.push(make_note(
            NoteType::Question,
            text.to_string(),
            Some(chunk.id.clone()),
            owner.clone(),
            owner_label.clone(),
        ));
    }

    if lower.contains("we decided")
        || lower.contains("we've decided")
        || lower.contains("we will go with")
        || lower.contains("let's go with")
        || lower.contains("decision is")
    {
        notes.push(make_note(
            NoteType::Decision,
            text.to_string(),
            Some(chunk.id.clone()),
            owner.clone(),
            owner_label.clone(),
        ));
    }

    if looks_like_action(&lower) && action_is_complete(&lower) {
        notes.push(make_note(
            NoteType::Action,
            text.to_string(),
            Some(chunk.id.clone()),
            owner.clone(),
            owner_label.clone(),
        ));
    }

    // Highlights are for complete-enough "you said" lines, not every fragment.
    if chunk.speaker == Speaker::You && highlight_worthy(text, &lower) {
        notes.push(make_note(
            NoteType::Highlight,
            text.to_string(),
            Some(chunk.id.clone()),
            owner,
            owner_label,
        ));
    }

    notes
}

fn is_junk(text: &str) -> bool {
    let t = text.trim().to_lowercase();
    if t.is_empty()
        || t == "[silence]"
        || t == "silence"
        || t == "(silence)"
        || t.contains("[silence]")
    {
        return true;
    }
    // Don't promote pure backchannels into notes/actions.
    let words: Vec<&str> = t
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .collect();
    const BACKCHANNEL: &[&str] = &[
        "yeah", "yes", "yep", "ok", "okay", "hm", "hmm", "mm", "mhm", "uh", "um", "oh", "right",
        "sure", "hello", "hi",
    ];
    !words.is_empty() && words.len() <= 12 && words.iter().all(|w| BACKCHANNEL.contains(w))
}

fn looks_like_action(lower: &str) -> bool {
    const MARKERS: &[&str] = &[
        "i'll ",
        "i will ",
        "i would ",
        "i'm going to ",
        "i am going to ",
        "i'll be ",
        "i will be ",
        "i would be ",
        "i'll take ",
        "i will take ",
        "can you ",
        "could you ",
        "please ",
        "action item",
        "i'll work ",
        "i will work ",
        "working on ",
        "walking on ", // common Whisper mis-hear of "working on"
        "i'll handle ",
        "i will handle ",
        "assign ",
        "todo:",
        "to-do:",
    ];
    MARKERS.iter().any(|m| lower.contains(m))
}

/// Reject dangling commitments like "So I'll be working on".
fn action_is_complete(lower: &str) -> bool {
    let words = lower.split_whitespace().count();
    if words < 6 {
        return false;
    }
    if ends_dangling(lower) {
        return false;
    }

    const VERBS: &[&str] = &[
        "working on ",
        "walking on ",
        "work on ",
        "going to ",
        "handle ",
        "take ",
        "own ",
        "ship ",
        "draft ",
        "write ",
        "build ",
        "fix ",
        "update ",
        "review ",
    ];
    for verb in VERBS {
        if let Some(idx) = lower.rfind(verb) {
            let after = lower[idx + verb.len()..]
                .trim()
                .trim_matches(|c: char| c.is_ascii_punctuation());
            return after.split_whitespace().count() >= 1 && !ends_dangling(after);
        }
    }
    true
}

fn ends_dangling(lower: &str) -> bool {
    let trimmed = lower.trim_end_matches(|c: char| c.is_ascii_punctuation() || c.is_whitespace());
    const DANGLES: &[&str] = &[
        " on", " to", " the", " a", " an", " of", " for", " and", " or", " but", " with", " my",
        " our", " your", " about", " into", " from", " working on", " walking on", " going to",
        " call it",
    ];
    DANGLES.iter().any(|d| trimmed.ends_with(d))
}

fn highlight_worthy(text: &str, lower: &str) -> bool {
    let words = text.split_whitespace().count();
    words >= 5 && !ends_dangling(lower) && !is_stall_text(text)
}

fn owner_from_speaker(speaker: &Speaker) -> (Option<Speaker>, Option<String>) {
    match speaker {
        Speaker::You => (Some(Speaker::You), Some("You".into())),
        Speaker::Others => (Some(Speaker::Others), Some("Others".into())),
        Speaker::Unknown => (Some(Speaker::Unknown), Some("Unknown".into())),
    }
}

fn make_note(
    note_type: NoteType,
    content: String,
    source_chunk_id: Option<String>,
    owner: Option<Speaker>,
    owner_label: Option<String>,
) -> Note {
    Note {
        id: new_id("note"),
        note_type,
        content,
        source_chunk_id,
        created_at: now_ms(),
        done: if matches!(note_type, NoteType::Action) {
            Some(false)
        } else {
            None
        },
        owner,
        owner_label,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_partial_action() {
        assert!(looks_like_action("so i'll be working on"));
        assert!(!action_is_complete("so i'll be working on"));
    }

    #[test]
    fn accepts_full_action() {
        let text = "so i'll be working on the resume generator";
        assert!(looks_like_action(text));
        assert!(action_is_complete(text));
    }
}
