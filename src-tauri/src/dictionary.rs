//! Editable speech dictionaries (Wispr Flow–style).
//!
//! Add phrases in plain text files under `dictionaries/`:
//! - `stall_phrases.txt` — multi-word hedges / tip-of-tongue
//! - `vocal_fillers.txt` — um / uh sounds
//! - `ambiguous_fillers.txt` — real words only stripped as asides
//! - `backtrack_phrases.txt` — reserved for future self-corrections
//!
//! One phrase per line. Lines starting with `#` are comments.

use std::sync::OnceLock;

static SPEECH_CLEANUP: OnceLock<SpeechCleanupDictionary> = OnceLock::new();

#[derive(Debug, Clone)]
pub struct SpeechCleanupDictionary {
    /// Multi-word hedges / tip-of-tongue stalls. Matched longest-first.
    pub stall_phrases: Vec<String>,
    /// Vocalized fillers (um, uh, …) almost never content.
    pub vocal_fillers: Vec<String>,
    /// Real English words only stripped as comma asides or whole utterances.
    pub ambiguous_fillers: Vec<String>,
    /// Reserved for future self-correction cleanup.
    #[allow(dead_code)]
    pub backtrack_phrases: Vec<String>,
}

fn parse_list(raw: &str) -> Vec<String> {
    let mut list: Vec<String> = raw
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty() && !line.starts_with('#'))
        .map(|line| line.to_lowercase())
        .collect();
    // Longest first so "you know what i mean" wins over "you know".
    list.sort_by_key(|s| std::cmp::Reverse(s.chars().count()));
    list.dedup();
    list
}

fn load() -> SpeechCleanupDictionary {
    SpeechCleanupDictionary {
        stall_phrases: parse_list(include_str!("../dictionaries/stall_phrases.txt")),
        vocal_fillers: parse_list(include_str!("../dictionaries/vocal_fillers.txt")),
        ambiguous_fillers: parse_list(include_str!("../dictionaries/ambiguous_fillers.txt")),
        backtrack_phrases: parse_list(include_str!("../dictionaries/backtrack_phrases.txt")),
    }
}

pub fn speech_cleanup() -> &'static SpeechCleanupDictionary {
    SPEECH_CLEANUP.get_or_init(load)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn loads_and_sorts_longest_first() {
        let dict = speech_cleanup();
        assert!(!dict.stall_phrases.is_empty());
        assert!(!dict.vocal_fillers.is_empty());
        assert!(dict.stall_phrases.iter().any(|s| s == "what you call it"));
        let you_know_what = dict
            .stall_phrases
            .iter()
            .position(|s| s == "you know what i mean");
        let you_know = dict.stall_phrases.iter().position(|s| s == "you know");
        assert!(you_know_what.is_some() && you_know.is_some());
        assert!(you_know_what.unwrap() < you_know.unwrap());
    }
}
