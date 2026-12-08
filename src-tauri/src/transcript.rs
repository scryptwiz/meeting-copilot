use crate::audio::AudioSegment;
use crate::models::{new_id, Speaker, TranscriptChunk};

/// Fast first-pass transcript for a captured audio window (rough wording).
pub fn transcribe_segment(segment: &AudioSegment) -> Option<TranscriptChunk> {
    #[cfg(feature = "whisper")]
    {
        let text = whisper_backend::transcribe(segment, DecodeMode::Draft)?;
        return Some(TranscriptChunk {
            id: new_id("chk"),
            t_start: segment.t_start,
            t_end: segment.t_end,
            speaker: segment.speaker.clone(),
            text,
            provisional: true,
        });
    }
    #[cfg(not(feature = "whisper"))]
    {
        let _ = segment;
        None
    }
}

/// Second pass over the full utterance audio — slower, better on accents.
/// Uses the on-screen draft as a hint so wording can settle into clearer English.
pub fn refine_utterance(
    samples: &[f32],
    speaker: &Speaker,
    t_start: f64,
    t_end: f64,
    draft: &str,
) -> Option<String> {
    #[cfg(feature = "whisper")]
    {
        if draft.trim().is_empty() || samples.len() < 6_400 {
            return None;
        }
        let segment = AudioSegment {
            speaker: speaker.clone(),
            samples: samples.to_vec(),
            t_start,
            t_end,
        };
        let text = whisper_backend::transcribe(
            &segment,
            DecodeMode::Refine {
                draft: draft.to_string(),
            },
        )?;
        if text.eq_ignore_ascii_case(draft.trim()) {
            return None;
        }
        Some(text)
    }
    #[cfg(not(feature = "whisper"))]
    {
        let _ = (samples, speaker, t_start, t_end, draft);
        None
    }
}

/// Whether a usable Whisper model was found on disk.
pub fn model_available() -> bool {
    #[cfg(feature = "whisper")]
    {
        return whisper_backend::model_path().is_some();
    }
    #[cfg(not(feature = "whisper"))]
    {
        false
    }
}

#[cfg(feature = "whisper")]
enum DecodeMode {
    Draft,
    Refine { draft: String },
}

fn cleanup_transcript(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn is_junk_transcript(text: &str) -> bool {
    let lower = text.to_lowercase();
    let compact = lower
        .chars()
        .filter(|c| c.is_alphanumeric() || c.is_whitespace())
        .collect::<String>();
    let compact = compact.split_whitespace().collect::<Vec<_>>().join(" ");

    if compact.is_empty()
        || compact == "silence"
        || compact.contains("silence")
        || compact == "music"
        || compact == "thank you"
        || compact == "thanks for watching"
        || compact == "subscribe"
    {
        return true;
    }

    if is_backchannel_only(&compact) {
        return true;
    }

    compact.split_whitespace().count() == 1 && compact.chars().count() <= 3
}

fn is_backchannel_only(lower: &str) -> bool {
    const TOKENS: &[&str] = &[
        "yeah", "yes", "yep", "yup", "ok", "okay", "hm", "hmm", "mm", "mhm", "uh", "um", "ah",
        "oh", "right", "sure", "true", "hello", "hi",
    ];
    let words: Vec<&str> = lower
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .collect();
    if words.is_empty() {
        return true;
    }
    if words.len() > 12 {
        return false;
    }
    words.iter().all(|w| TOKENS.contains(w))
}

#[cfg(feature = "whisper")]
mod whisper_backend {
    use super::*;
    use std::collections::HashMap;
    use std::path::PathBuf;
    use std::sync::{Mutex, OnceLock};
    use whisper_rs::{FullParams, SamplingStrategy, WhisperContext, WhisperContextParameters};

    /// Soft meeting prompt — biases spelling/context without forcing wording.
    const MEETING_PROMPT: &str = "Meeting transcript in English. Speakers may have West African, Nigerian, or other English accents. Prefer real meeting words: LinkedIn, App Store, employer, demo, feedback, scheduling. Names and action items matter.";

    pub fn model_path() -> Option<PathBuf> {
        if let Ok(p) = std::env::var("MEETING_COPILOT_WHISPER_MODEL") {
            let path = PathBuf::from(p);
            if path.is_file() {
                return Some(path);
            }
        }

        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
        let candidates = [
            root.join("models/ggml-medium.bin"),
            root.join("models/ggml-small.bin"),
            root.join("models/ggml-small.en.bin"),
            root.join("models/ggml-base.bin"),
            root.join("models/ggml-base.en.bin"),
            root.join("../ggml-small.bin"),
            root.join("../ggml-base.en.bin"),
            std::env::current_exe()
                .ok()
                .and_then(|p| p.parent().map(|d| d.join("models/ggml-small.bin")))
                .unwrap_or_default(),
            std::env::current_exe()
                .ok()
                .and_then(|p| p.parent().map(|d| d.join("models/ggml-base.en.bin")))
                .unwrap_or_default(),
        ];

        candidates.into_iter().find(|p| p.is_file())
    }

    fn context() -> Option<&'static WhisperContext> {
        static CTX: OnceLock<Option<WhisperContext>> = OnceLock::new();
        CTX.get_or_init(|| {
            let path = model_path()?;
            eprintln!("loading whisper model from {}", path.display());
            WhisperContext::new_with_params(
                path.to_string_lossy().as_ref(),
                WhisperContextParameters::default(),
            )
            .map_err(|err| {
                eprintln!("failed to load whisper model: {err}");
                err
            })
            .ok()
        })
        .as_ref()
    }

    fn whisper_lock() -> &'static Mutex<()> {
        static LOCK: OnceLock<Mutex<()>> = OnceLock::new();
        LOCK.get_or_init(|| Mutex::new(()))
    }

    fn prompt_memory() -> &'static Mutex<HashMap<String, String>> {
        static PROMPTS: OnceLock<Mutex<HashMap<String, String>>> = OnceLock::new();
        PROMPTS.get_or_init(|| Mutex::new(HashMap::new()))
    }

    fn speaker_key(speaker: &Speaker) -> &'static str {
        match speaker {
            Speaker::You => "you",
            Speaker::Others => "others",
            Speaker::Unknown => "unknown",
        }
    }

    fn prior_prompt(speaker: &Speaker, mode: &DecodeMode) -> String {
        let key = speaker_key(speaker);
        let prior = prompt_memory()
            .lock()
            .ok()
            .and_then(|g| g.get(key).cloned())
            .unwrap_or_default();
        let prior = trim_prompt(&prior, 180);
        let mut prompt = if prior.is_empty() {
            MEETING_PROMPT.to_string()
        } else {
            format!("{MEETING_PROMPT} {prior}")
        };
        if let DecodeMode::Refine { draft } = mode {
            let draft = trim_prompt(draft, 220);
            prompt = format!(
                "{prompt} Rough draft of this clip: {draft}. Correct to the words actually spoken, keeping meaning."
            );
        }
        prompt
    }

    fn remember_prompt(speaker: &Speaker, text: &str) {
        let key = speaker_key(speaker).to_string();
        if let Ok(mut g) = prompt_memory().lock() {
            let combined = match g.get(&key) {
                Some(prev) => format!("{prev} {text}"),
                None => text.to_string(),
            };
            g.insert(key, trim_prompt(&combined, 280));
        }
    }

    fn trim_prompt(text: &str, max_chars: usize) -> String {
        let t = text.split_whitespace().collect::<Vec<_>>().join(" ");
        if t.chars().count() <= max_chars {
            return t;
        }
        let mut acc = String::new();
        for w in t.split_whitespace().rev() {
            if acc.is_empty() {
                acc = w.to_string();
            } else if acc.chars().count() + w.chars().count() + 1 > max_chars {
                break;
            } else {
                acc = format!("{w} {acc}");
            }
        }
        acc
    }

    pub fn transcribe(segment: &AudioSegment, mode: DecodeMode) -> Option<String> {
        if segment.samples.len() < 6_400 {
            return None;
        }

        let _guard = whisper_lock().lock().ok()?;
        let ctx = context()?;
        let mut state = ctx.create_state().ok()?;

        let mut params = match &mode {
            DecodeMode::Draft => FullParams::new(SamplingStrategy::Greedy { best_of: 1 }),
            DecodeMode::Refine { .. } => FullParams::new(SamplingStrategy::BeamSearch {
                beam_size: 8,
                patience: -1.0,
            }),
        };
        params.set_language(Some("en"));
        params.set_translate(false);
        params.set_print_special(false);
        params.set_print_progress(false);
        params.set_print_realtime(false);
        params.set_print_timestamps(false);
        params.set_no_context(false);
        params.set_single_segment(true);
        params.set_split_on_word(true);
        params.set_suppress_blank(true);
        params.set_suppress_nst(true);
        params.set_temperature(0.0);
        params.set_temperature_inc(0.0);
        params.set_entropy_thold(2.4);
        params.set_no_speech_thold(0.55);
        let threads = std::thread::available_parallelism()
            .map(|n| n.get().clamp(2, 6) as i32)
            .unwrap_or(4);
        params.set_n_threads(threads);

        let prompt = prior_prompt(&segment.speaker, &mode).replace('\0', "");
        params.set_initial_prompt(&prompt);

        state.full(params, &segment.samples).ok()?;

        let mut text = String::new();
        for segment_out in state.as_iter() {
            let piece = segment_out.to_string();
            let piece = piece.trim();
            if piece.is_empty() {
                continue;
            }
            if !text.is_empty() {
                text.push(' ');
            }
            text.push_str(piece);
        }

        let text = cleanup_transcript(text.trim());
        if text.is_empty() || is_junk_transcript(&text) {
            return None;
        }

        remember_prompt(&segment.speaker, &text);
        Some(text)
    }
}

#[allow(dead_code)]
pub fn make_chunk(speaker: Speaker, t_start: f64, t_end: f64, text: &str) -> TranscriptChunk {
    TranscriptChunk {
        id: new_id("chk"),
        t_start,
        t_end,
        speaker,
        text: text.to_string(),
        provisional: false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn drops_backchannel_loops() {
        assert!(is_junk_transcript("Yeah. -hm. Yeah. -hm. Yeah"));
        assert!(is_junk_transcript("hm"));
        assert!(!is_junk_transcript(
            "I'm currently having issues with the App Store"
        ));
    }
}
