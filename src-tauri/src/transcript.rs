use crate::audio::AudioSegment;
use crate::models::{new_id, Speaker, TranscriptChunk};

pub fn transcribe_segment(segment: &AudioSegment) -> Option<TranscriptChunk> {
    #[cfg(feature = "parakeet")]
    {
        let text = parakeet_backend::transcribe(&segment.samples)?;
        return Some(TranscriptChunk {
            id: new_id("chk"),
            t_start: segment.t_start,
            t_end: segment.t_end,
            speaker: segment.speaker.clone(),
            text,
            provisional: true,
        });
    }
    #[cfg(not(feature = "parakeet"))]
    {
        let _ = segment;
        None
    }
}

pub fn refine_utterance(
    samples: &[f32],
    speaker: &Speaker,
    t_start: f64,
    t_end: f64,
    draft: &str,
) -> Option<String> {
    let _ = (speaker, t_start, t_end);
    #[cfg(feature = "parakeet")]
    {
        if draft.trim().is_empty() || samples.len() < 6_400 {
            return None;
        }
        let text = parakeet_backend::transcribe(samples)?;
        let picked = prefer_fuller_transcript(draft, &text)?;
        if picked.eq_ignore_ascii_case(draft.trim()) {
            return None;
        }
        Some(picked)
    }
    #[cfg(not(feature = "parakeet"))]
    {
        let _ = (samples, draft);
        None
    }
}

pub fn prefer_fuller_transcript(draft: &str, refined: &str) -> Option<String> {
    let draft = cleanup_transcript(draft.trim());
    let refined = cleanup_transcript(refined.trim());
    if refined.is_empty() || is_junk_transcript(&refined) {
        return None;
    }
    let d = word_count(&draft);
    let r = word_count(&refined);
    if r + 1 < d {
        return None;
    }
    if r <= d && is_token_subset(&refined, &draft) && draft != refined {
        return None;
    }
    Some(refined)
}

pub fn model_available() -> bool {
    #[cfg(feature = "parakeet")]
    {
        return parakeet_backend::model_dir().is_some();
    }
    #[cfg(not(feature = "parakeet"))]
    {
        false
    }
}

fn cleanup_transcript(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn word_count(text: &str) -> usize {
    text.split_whitespace().count()
}

fn is_token_subset(shorter: &str, longer: &str) -> bool {
    let long: Vec<String> = longer
        .to_lowercase()
        .split_whitespace()
        .map(|w| {
            w.trim_matches(|c: char| c.is_ascii_punctuation())
                .to_string()
        })
        .filter(|w| !w.is_empty())
        .collect();
    let short: Vec<String> = shorter
        .to_lowercase()
        .split_whitespace()
        .map(|w| {
            w.trim_matches(|c: char| c.is_ascii_punctuation())
                .to_string()
        })
        .filter(|w| !w.is_empty())
        .collect();
    if short.is_empty() || short.len() > long.len() {
        return false;
    }
    short.iter().all(|w| long.iter().any(|l| l == w))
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
        || compact == "music"
        || compact == "thank you"
        || compact == "thanks for watching"
        || compact == "subscribe"
        || compact == "you"
        || compact == "thank you for watching"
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

#[cfg(feature = "parakeet")]
mod parakeet_backend {
    use super::*;
    use std::path::{Path, PathBuf};
    use std::sync::{Mutex, OnceLock};

    use parakeet_rs::{ExecutionConfig, ParakeetTDT, TimestampMode, Transcriber};

    pub fn model_dir() -> Option<PathBuf> {
        if let Ok(p) = std::env::var("MEETING_COPILOT_PARAKEET_MODEL") {
            let path = PathBuf::from(p);
            if is_model_dir(&path) {
                return Some(path);
            }
        }

        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
        let candidates = [
            root.join("models/parakeet-tdt-0.6b-v3-int8"),
            root.join("models/parakeet-tdt-0.6b-v3"),
            std::env::current_exe()
                .ok()
                .and_then(|p| p.parent().map(|d| d.join("models/parakeet-tdt-0.6b-v3-int8")))
                .unwrap_or_default(),
        ];
        candidates.into_iter().find(|p| is_model_dir(p))
    }

    fn is_model_dir(path: &Path) -> bool {
        path.is_dir()
            && path.join("vocab.txt").is_file()
            && (path.join("encoder-model.int8.onnx").is_file()
                || path.join("encoder-model.onnx").is_file())
            && (path.join("decoder_joint-model.int8.onnx").is_file()
                || path.join("decoder_joint-model.onnx").is_file())
    }

    fn engine() -> Option<&'static Mutex<ParakeetTDT>> {
        static ENGINE: OnceLock<Option<Mutex<ParakeetTDT>>> = OnceLock::new();
        ENGINE
            .get_or_init(|| {
                let dir = model_dir()?;
                eprintln!("loading Parakeet TDT from {}", dir.display());
                let env = match parakeet_rs::ort::init().build() {
                    Ok(env) => env,
                    Err(err) => {
                        eprintln!("failed to init ONNX Runtime: {err}");
                        return None;
                    }
                };
                let config = ExecutionConfig::new().with_environment(env);
                match ParakeetTDT::from_pretrained(&dir, Some(config)) {
                    Ok(model) => Some(Mutex::new(model)),
                    Err(err) => {
                        eprintln!("failed to load Parakeet model: {err}");
                        None
                    }
                }
            })
            .as_ref()
    }

    pub fn transcribe(samples: &[f32]) -> Option<String> {
        if samples.len() < 6_400 {
            return None;
        }
        let engine = engine()?;
        let mut guard = engine.lock().ok()?;
        let result = guard
            .transcribe_samples(samples.to_vec(), 16_000, 1, Some(TimestampMode::Sentences))
            .map_err(|err| {
                eprintln!("parakeet transcription failed: {err}");
                err
            })
            .ok()?;
        let text = cleanup_transcript(result.text.trim());
        if text.is_empty() || is_junk_transcript(&text) {
            return None;
        }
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
        assert!(!is_junk_transcript("Please break the silence on this"));
    }

    #[test]
    fn keeps_fuller_draft_when_refine_drops_words() {
        assert!(prefer_fuller_transcript(
            "I'll take the Markdown export and aim for Thursday",
            "I'll take the export"
        )
        .is_none());
        assert_eq!(
            prefer_fuller_transcript(
                "I'll take the export",
                "I'll take the Markdown export and aim for Thursday"
            )
            .as_deref(),
            Some("I'll take the Markdown export and aim for Thursday")
        );
    }
}

#[cfg(all(test, feature = "parakeet"))]
mod parakeet_smoke {
    use super::parakeet_backend;

    #[test]
    fn loads_and_transcribes_silence_window() {
        assert!(parakeet_backend::model_dir().is_some());
        // 1s of near-silence at 16kHz — should return None (junk/empty), not panic.
        let samples = vec![0.0001_f32; 16_000];
        let _ = parakeet_backend::transcribe(&samples);
    }
}
