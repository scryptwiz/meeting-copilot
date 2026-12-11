//! Merge fragmentary Whisper chunks into complete utterances before notes fire.
//!
//! Fixed audio windows often cut mid-thought ("So I'll be working on" / "the resume
//! part."). This assembler holds those pieces until the thought looks finished or
//! the speaker pauses long enough, then emits one combined transcript chunk.

use std::time::{Duration, Instant};

use crate::dictionary::speech_cleanup;
use crate::models::{new_id, Speaker, TranscriptChunk};

const FLUSH_AFTER: Duration = Duration::from_millis(2600);
/// Keep dangling / incomplete thoughts open longer so the object can arrive.
const FLUSH_INCOMPLETE_AFTER: Duration = Duration::from_millis(5500);

#[derive(Default)]
pub struct UtteranceAssembler {
    you: Pending,
    others: Pending,
}

#[derive(Default)]
struct Pending {
    parts: Vec<Part>,
    last_at: Option<Instant>,
}

struct Part {
    chunk: TranscriptChunk,
    samples: Vec<f32>,
}

/// Draft utterance ready for the live transcript, plus PCM for the refine pass.
pub struct AssembledUtterance {
    pub chunk: TranscriptChunk,
    pub samples: Vec<f32>,
}

pub enum AssembleResult {
    /// Still waiting for the rest of the thought.
    Hold,
    /// Ready to publish as a single transcript line + notes source.
    Ready(AssembledUtterance),
}

impl UtteranceAssembler {
    pub fn push(&mut self, chunk: TranscriptChunk, samples: Vec<f32>) -> AssembleResult {
        let speaker = chunk.speaker.clone();
        let pending = self.bucket_mut(&speaker);
        pending.parts.push(Part { chunk, samples });
        pending.last_at = Some(Instant::now());

        let merged = merge_parts(&pending.parts);
        if utterance_complete(&merged.chunk.text) {
            AssembleResult::Ready(self.take(&merged.chunk.speaker))
        } else {
            AssembleResult::Hold
        }
    }

    /// Flush any speaker who has been quiet long enough (stall / end of thought).
    pub fn poll_timeouts(&mut self) -> Vec<AssembledUtterance> {
        let mut out = Vec::new();
        for speaker in [Speaker::You, Speaker::Others, Speaker::Unknown] {
            let due = {
                let pending = self.bucket(&speaker);
                if pending.parts.is_empty() {
                    false
                } else {
                    let merged = merge_parts(&pending.parts);
                    let wait = if !utterance_complete(&merged.chunk.text) {
                        FLUSH_INCOMPLETE_AFTER
                    } else {
                        FLUSH_AFTER
                    };
                    pending.last_at.is_some_and(|t| t.elapsed() >= wait)
                }
            };
            if due {
                out.push(self.take(&speaker));
            }
        }
        out
    }

    /// Meeting ended / pause — emit whatever is still buffered.
    pub fn flush_all(&mut self) -> Vec<AssembledUtterance> {
        let mut out = Vec::new();
        for speaker in [Speaker::You, Speaker::Others, Speaker::Unknown] {
            if !self.bucket(&speaker).parts.is_empty() {
                out.push(self.take(&speaker));
            }
        }
        out
    }

    fn take(&mut self, speaker: &Speaker) -> AssembledUtterance {
        let pending = self.bucket_mut(speaker);
        let merged = merge_parts(&pending.parts);
        pending.parts.clear();
        pending.last_at = None;
        merged
    }

    fn bucket(&self, speaker: &Speaker) -> &Pending {
        match speaker {
            Speaker::You => &self.you,
            Speaker::Others | Speaker::Unknown => &self.others,
        }
    }

    fn bucket_mut(&mut self, speaker: &Speaker) -> &mut Pending {
        match speaker {
            Speaker::You => &mut self.you,
            Speaker::Others | Speaker::Unknown => &mut self.others,
        }
    }
}

fn merge_parts(parts: &[Part]) -> AssembledUtterance {
    let first = parts.first();
    let last = parts.last();
    let speaker = first
        .map(|p| p.chunk.speaker.clone())
        .unwrap_or(Speaker::Unknown);
    let t_start = first.map(|p| p.chunk.t_start).unwrap_or(0.0);
    let t_end = last.map(|p| p.chunk.t_end).unwrap_or(t_start);

    let mut text = String::new();
    let mut samples = Vec::new();
    for part in parts {
        samples.extend_from_slice(&part.samples);
        let piece = part.chunk.text.trim();
        if piece.is_empty() {
            continue;
        }
        if text.is_empty() {
            text.push_str(piece);
            continue;
        }
        text = merge_fragment(&text, piece);
    }

    AssembledUtterance {
        chunk: TranscriptChunk {
            id: new_id("chk"),
            t_start,
            t_end,
            speaker,
            text: cleanup_merged(&text),
            provisional: true,
        },
        samples,
    }
}

fn cleanup_merged(text: &str) -> String {
    strip_stall_phrases(text)
}

/// Join Whisper fragments without dropping new words (only strip overlap tails).
fn merge_fragment(existing: &str, piece: &str) -> String {
    let existing_words: Vec<&str> = existing.split_whitespace().collect();
    let piece_words: Vec<&str> = piece.split_whitespace().collect();
    if piece_words.is_empty() {
        return existing.to_string();
    }
    if existing_words.is_empty() {
        return piece.to_string();
    }

    let max_overlap = existing_words.len().min(piece_words.len());
    let mut overlap = 0;
    for n in (1..=max_overlap).rev() {
        let left = &existing_words[existing_words.len() - n..];
        let right = &piece_words[..n];
        if left
            .iter()
            .zip(right.iter())
            .all(|(a, b)| a.eq_ignore_ascii_case(b))
        {
            overlap = n;
            break;
        }
    }

    let mut out = existing_words.join(" ");
    let rest = &piece_words[overlap..];
    if !rest.is_empty() {
        out.push(' ');
        out.push_str(&rest.join(" "));
    }
    out
}

/// Remove stall / filler phrases from spoken text while keeping the real content.
/// Phrases come from `dictionaries/speech_cleanup.json`.
pub fn strip_stall_phrases(text: &str) -> String {
    let dict = speech_cleanup();
    let mut out = text.split_whitespace().collect::<Vec<_>>().join(" ");
    // Repeat passes so overlapping / repeated fillers all get cleared.
    for _ in 0..4 {
        let before = out.clone();
        for stall in &dict.stall_phrases {
            out = remove_stall_occurrence(&out, stall, false);
        }
        for filler in &dict.vocal_fillers {
            out = remove_stall_occurrence(&out, filler, false);
        }
        for filler in &dict.ambiguous_fillers {
            out = remove_stall_occurrence(&out, filler, true);
        }
        out = out.split_whitespace().collect::<Vec<_>>().join(" ");
        if out == before {
            break;
        }
    }
    out.trim_matches(|c: char| c.is_ascii_punctuation() || c.is_whitespace())
        .trim()
        .to_string()
}

fn remove_stall_occurrence(text: &str, stall: &str, ambiguous: bool) -> String {
    let lower = text.to_lowercase();
    let stall_lower = stall.to_lowercase();
    let mut search_from = 0;
    let mut out = String::with_capacity(text.len());
    let chars: Vec<char> = text.chars().collect();
    let lower_chars: Vec<char> = lower.chars().collect();
    let stall_chars: Vec<char> = stall_lower.chars().collect();

    while search_from < lower_chars.len() {
        if let Some(rel) = find_subslice(&lower_chars[search_from..], &stall_chars) {
            let start = search_from + rel;
            let end = start + stall_chars.len();
            let boundary = is_phrase_boundary(&lower_chars, start, end);
            let aside = !ambiguous || is_comma_aside(&lower_chars, start, end);
            if boundary && aside {
                out.extend(chars[search_from..start].iter().copied());
                let mut skip_to = end;
                if skip_to < chars.len() && matches!(chars[skip_to], ',' | '.' | ';' | ':') {
                    skip_to += 1;
                }
                search_from = skip_to;
            } else {
                out.push(chars[search_from]);
                search_from += 1;
            }
        } else {
            out.extend(chars[search_from..].iter().copied());
            break;
        }
    }
    out
}

/// Ambiguous fillers only drop when whole utterance, leading aside, or comma-wrapped.
fn is_comma_aside(chars: &[char], start: usize, end: usize) -> bool {
    let whole = start == 0 && end >= chars.len();
    if whole {
        return true;
    }
    let left_comma = start > 0 && chars[start - 1] == ',';
    let right_comma = end < chars.len() && chars[end] == ',';
    let leading_aside = start == 0
        && end < chars.len()
        && (chars[end] == ',' || chars[end].is_whitespace());
    left_comma || right_comma || leading_aside
}

fn find_subslice(hay: &[char], needle: &[char]) -> Option<usize> {
    if needle.is_empty() || hay.len() < needle.len() {
        return None;
    }
    (0..=(hay.len() - needle.len())).find(|&i| hay[i..i + needle.len()] == needle[..])
}

fn is_phrase_boundary(chars: &[char], start: usize, end: usize) -> bool {
    let left_ok = start == 0 || chars[start - 1].is_whitespace() || is_boundary_punct(chars[start - 1]);
    let right_ok = end >= chars.len()
        || chars[end].is_whitespace()
        || is_boundary_punct(chars[end]);
    left_ok && right_ok
}

fn is_boundary_punct(c: char) -> bool {
    matches!(c, ',' | '.' | ';' | ':' | '!' | '?' | '"' | '\'' | '-' | '—')
}

/// True when the text is only stall / filler (nothing substantive left).
pub fn is_stall_text(text: &str) -> bool {
    let cleaned = strip_stall_phrases(text);
    cleaned.is_empty()
        || cleaned
            .chars()
            .all(|c| c.is_whitespace() || c.is_ascii_punctuation())
}

fn utterance_complete(text: &str) -> bool {
    let t = text.trim();
    if t.is_empty() {
        return false;
    }

    let lower = t.to_lowercase();
    let words = word_count(t);

    // Pure stall / filler — keep holding so it can attach to the real sentence.
    if is_stall_text(t) {
        return false;
    }

    // Clear end punctuation and enough substance → done.
    if matches!(t.chars().last(), Some('.' | '!' | '?')) && words >= 5 && !ends_incomplete(&lower)
    {
        return true;
    }

    // Commitment phrases need an object after the verb, not just "I'll be working on".
    if starts_commitment(&lower) {
        return commitment_has_object(&lower) && !ends_incomplete(&lower) && words >= 6;
    }

    // Generic speech: need enough words and no dangling preposition.
    words >= 8 && !ends_incomplete(&lower)
}

fn starts_commitment(lower: &str) -> bool {
    const HEADS: &[&str] = &[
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
        "i'll work ",
        "i will work ",
        "i'll handle ",
        "i will handle ",
        "and i'll ",
        "and i will ",
        "so i'll ",
        "so i will ",
    ];
    HEADS.iter().any(|h| lower.contains(h))
}

fn commitment_has_object(lower: &str) -> bool {
    // After a commitment verb we want a noun-ish tail, not a dangling preposition.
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
            let after = lower[idx + verb.len()..].trim();
            let after = after.trim_matches(|c: char| c.is_ascii_punctuation());
            if after.split_whitespace().count() >= 1 && !ends_incomplete(after) {
                return true;
            }
            return false;
        }
    }
    // Commitment without a known verb pattern — require length only.
    word_count(lower) >= 8
}

fn ends_incomplete(lower: &str) -> bool {
    let trimmed = lower
        .trim_end_matches(|c: char| c.is_ascii_punctuation() || c.is_whitespace());
    const DANGLES: &[&str] = &[
        " on",
        " to",
        " the",
        " a",
        " an",
        " of",
        " for",
        " and",
        " or",
        " but",
        " with",
        " my",
        " our",
        " your",
        " its",
        " it's",
        " about",
        " into",
        " from",
        " like",
        " call it",
        " working on",
        " walking on",
        " going to",
        " be working on",
        " be walking on",
    ];
    DANGLES.iter().any(|d| trimmed.ends_with(d))
}

fn word_count(text: &str) -> usize {
    text.split_whitespace().count()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn holds_partial_action() {
        assert!(!utterance_complete("So I'll be working on"));
        assert!(!utterance_complete("And I'll go walking on"));
    }

    #[test]
    fn completes_full_action() {
        assert!(utterance_complete(
            "So I'll be working on the resume generator."
        ));
        assert!(utterance_complete(
            "And I'll go walking on the resume generator"
        ));
    }

    #[test]
    fn stall_alone_is_incomplete() {
        assert!(!utterance_complete("what you call it."));
        assert!(!utterance_complete("um, you know, let me think"));
        assert!(is_stall_text("uh, hang on a second"));
    }

    #[test]
    fn strips_stalls_from_real_sentence() {
        let cleaned = strip_stall_phrases(
            "So I'll be working on, what you call it, the resume generator, you know",
        );
        assert!(cleaned.to_lowercase().contains("resume generator"));
        assert!(!cleaned.to_lowercase().contains("what you call it"));
        assert!(!cleaned.to_lowercase().contains("you know"));
    }

    #[test]
    fn keeps_real_like_and_right() {
        let cleaned = strip_stall_phrases("I like the design on the right side");
        assert_eq!(cleaned.to_lowercase(), "i like the design on the right side");
    }

    #[test]
    fn merge_keeps_new_tail_words() {
        let merged = merge_fragment(
            "So I'll be working on the resume",
            "working on the resume generator tomorrow",
        );
        assert!(merged.to_lowercase().contains("generator tomorrow"));
        assert!(merged.to_lowercase().contains("so i'll be working"));
    }
}
