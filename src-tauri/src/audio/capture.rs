use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{ErrorKind, SampleFormat, Stream, StreamConfig};
use crossbeam_channel::{unbounded, Receiver, Sender};
use serde::Serialize;
use thiserror::Error;

use crate::models::Speaker;

const TARGET_RATE: u32 = 16_000;
const MIN_UTTERANCE_SECS: f32 = 2.0;
const MAX_UTTERANCE_SECS: f32 = 24.0;
const SILENCE_END_SECS: f32 = 1.35;
const SILENCE_RMS: f32 = 0.007;
const OVERLAP_SECS: f32 = 0.7;

#[derive(Debug, Error)]
pub enum CaptureError {
    #[error("no default microphone device")]
    NoMic,
    #[error("failed to configure microphone: {0}")]
    MicConfig(String),
    #[error("failed to start microphone stream: {0}")]
    MicStream(String),
    #[error("failed to configure system audio: {0}")]
    SystemConfig(String),
    #[error("failed to start system audio stream: {0}")]
    SystemStream(String),
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CaptureStatus {
    pub mic_active: bool,
    pub system_active: bool,
    pub mic_level: f32,
    pub system_level: f32,
    pub message: String,
}

#[derive(Debug, Clone)]
#[allow(dead_code)] // fields are consumed by the Whisper path when enabled
pub struct AudioSegment {
    pub speaker: Speaker,
    pub samples: Vec<f32>,
    /// Seconds from capture start.
    pub t_start: f64,
    pub t_end: f64,
}

enum RawPacket {
    Samples {
        speaker: Speaker,
        samples: Vec<f32>,
        sample_rate: u32,
        channels: u16,
    },
}

enum ControlMsg {
    RebuildSystem,
}

struct SharedCaptureState {
    system_stream: Mutex<Option<Stream>>,
    /// Holds the macOS process-tap aggregate alive while the system stream runs.
    #[cfg(target_os = "macos")]
    system_loopback: Mutex<Option<crate::audio::macos_loopback::LoopbackGuard>>,
    mic_active: AtomicBool,
    system_active: AtomicBool,
    message: Mutex<String>,
    levels: Mutex<(f32, f32)>,
    output_device_name: Mutex<String>,
}

pub struct AudioCapture {
    _mic_stream: Option<Stream>,
    shared: Arc<SharedCaptureState>,
    stop: Arc<AtomicBool>,
    paused: Arc<AtomicBool>,
    worker: Option<JoinHandle<()>>,
    supervisor: Option<JoinHandle<()>>,
}

impl AudioCapture {
    pub fn start(segment_tx: Sender<AudioSegment>) -> Result<Self, CaptureError> {
        let host = cpal::default_host();
        let stop = Arc::new(AtomicBool::new(false));
        let paused = Arc::new(AtomicBool::new(false));
        let (raw_tx, raw_rx) = unbounded::<RawPacket>();
        let (control_tx, control_rx) = unbounded::<ControlMsg>();

        let shared = Arc::new(SharedCaptureState {
            system_stream: Mutex::new(None),
            #[cfg(target_os = "macos")]
            system_loopback: Mutex::new(None),
            mic_active: AtomicBool::new(false),
            system_active: AtomicBool::new(false),
            message: Mutex::new(String::new()),
            levels: Mutex::new((0.0, 0.0)),
            output_device_name: Mutex::new(String::new()),
        });

        let mut messages = Vec::new();

        let mic_stream = match open_mic(
            &host,
            raw_tx.clone(),
            stop.clone(),
            paused.clone(),
            shared.clone(),
        ) {
            Ok(stream) => {
                shared.mic_active.store(true, Ordering::SeqCst);
                messages.push("Microphone connected".to_string());
                Some(stream)
            }
            Err(err) => {
                messages.push(format!("Microphone unavailable: {err}"));
                None
            }
        };

        match open_system(
            &host,
            raw_tx.clone(),
            stop.clone(),
            paused.clone(),
            shared.clone(),
            control_tx.clone(),
        ) {
            Ok((stream, device_name)) => {
                shared.system_active.store(true, Ordering::SeqCst);
                if let Ok(mut name) = shared.output_device_name.lock() {
                    *name = device_name.clone();
                }
                if let Ok(mut slot) = shared.system_stream.lock() {
                    *slot = Some(stream);
                }
                messages.push(format!(
                    "System audio connected via “{device_name}” (headphones and speakers)"
                ));
            }
            Err(err) => {
                messages.push(format!(
                    "System audio unavailable ({err}). Mic-only mode — grant System Audio Recording in Settings if on macOS."
                ));
            }
        }

        if let Ok(mut msg) = shared.message.lock() {
            *msg = messages.join(" · ");
        }

        if !shared.mic_active.load(Ordering::SeqCst) && !shared.system_active.load(Ordering::SeqCst)
        {
            return Err(CaptureError::NoMic);
        }

        let worker_stop = stop.clone();
        let worker = thread::spawn(move || process_packets(raw_rx, segment_tx, worker_stop));

        let supervisor_stop = stop.clone();
        let supervisor_paused = paused.clone();
        let supervisor_shared = shared.clone();
        let supervisor = thread::spawn(move || {
            supervise_system_audio(
                control_rx,
                control_tx,
                raw_tx,
                supervisor_stop,
                supervisor_paused,
                supervisor_shared,
            )
        });

        Ok(Self {
            _mic_stream: mic_stream,
            shared,
            stop,
            paused,
            worker: Some(worker),
            supervisor: Some(supervisor),
        })
    }

    pub fn pause(&self) {
        self.paused.store(true, Ordering::SeqCst);
        if let Some(s) = &self._mic_stream {
            let _ = s.pause();
        }
        if let Ok(guard) = self.shared.system_stream.lock() {
            if let Some(s) = guard.as_ref() {
                let _ = s.pause();
            }
        }
    }

    pub fn resume(&self) {
        self.paused.store(false, Ordering::SeqCst);
        if let Some(s) = &self._mic_stream {
            let _ = s.play();
        }
        if let Ok(guard) = self.shared.system_stream.lock() {
            if let Some(s) = guard.as_ref() {
                let _ = s.play();
            }
        }
    }

    pub fn status(&self) -> CaptureStatus {
        let (mic_level, system_level) = self
            .shared
            .levels
            .lock()
            .map(|g| *g)
            .unwrap_or((0.0, 0.0));
        let message = self
            .shared
            .message
            .lock()
            .map(|m| m.clone())
            .unwrap_or_default();
        CaptureStatus {
            mic_active: self.shared.mic_active.load(Ordering::SeqCst),
            system_active: self.shared.system_active.load(Ordering::SeqCst),
            mic_level,
            system_level,
            message,
        }
    }
}

impl Drop for AudioCapture {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        if let Some(handle) = self.supervisor.take() {
            let _ = handle.join();
        }
        if let Some(handle) = self.worker.take() {
            let _ = handle.join();
        }
    }
}

fn supervise_system_audio(
    control_rx: Receiver<ControlMsg>,
    control_tx: Sender<ControlMsg>,
    raw_tx: Sender<RawPacket>,
    stop: Arc<AtomicBool>,
    paused: Arc<AtomicBool>,
    shared: Arc<SharedCaptureState>,
) {
    let mut last_device = shared
        .output_device_name
        .lock()
        .map(|n| n.clone())
        .unwrap_or_default();

    while !stop.load(Ordering::SeqCst) {
        let mut rebuild = false;

        match control_rx.recv_timeout(Duration::from_millis(750)) {
            Ok(ControlMsg::RebuildSystem) => rebuild = true,
            Err(crossbeam_channel::RecvTimeoutError::Timeout) => {}
            Err(crossbeam_channel::RecvTimeoutError::Disconnected) => break,
        }

        // Also watch for default output device swaps (speakers ↔ headphones).
        let host = cpal::default_host();
        if let Some(device) = host.default_output_device() {
            let name = device_label(&device);
            if !last_device.is_empty() && name != last_device {
                rebuild = true;
            }
            last_device = name;
        }

        if !rebuild {
            continue;
        }

        // Drop the old stream (and macOS tap guard) first so Core Audio can release the tap.
        if let Ok(mut slot) = shared.system_stream.lock() {
            *slot = None;
        }
        #[cfg(target_os = "macos")]
        if let Ok(mut guard) = shared.system_loopback.lock() {
            *guard = None;
        }
        shared.system_active.store(false, Ordering::SeqCst);
        thread::sleep(Duration::from_millis(150));

        match open_system(
            &host,
            raw_tx.clone(),
            stop.clone(),
            paused.clone(),
            shared.clone(),
            control_tx.clone(),
        ) {
            Ok((stream, device_name)) => {
                last_device = device_name.clone();
                if let Ok(mut name) = shared.output_device_name.lock() {
                    *name = device_name.clone();
                }
                if let Ok(mut slot) = shared.system_stream.lock() {
                    *slot = Some(stream);
                }
                shared.system_active.store(true, Ordering::SeqCst);
                if let Ok(mut msg) = shared.message.lock() {
                    *msg = format!(
                        "System audio reconnected via “{device_name}” (headphones and speakers)"
                    );
                }
                eprintln!("system audio reconnected on {device_name}");
            }
            Err(err) => {
                shared.system_active.store(false, Ordering::SeqCst);
                if let Ok(mut msg) = shared.message.lock() {
                    *msg = format!(
                        "System audio dropped after device change ({err}). Waiting to reconnect…"
                    );
                }
                eprintln!("system audio rebuild failed: {err}");
                // Try again shortly.
                let _ = control_tx.send(ControlMsg::RebuildSystem);
                thread::sleep(Duration::from_millis(800));
            }
        }
    }
}

fn open_mic(
    host: &cpal::Host,
    tx: Sender<RawPacket>,
    stop: Arc<AtomicBool>,
    paused: Arc<AtomicBool>,
    shared: Arc<SharedCaptureState>,
) -> Result<Stream, CaptureError> {
    let device = host.default_input_device().ok_or(CaptureError::NoMic)?;
    let supported = device
        .default_input_config()
        .map_err(|e| CaptureError::MicConfig(e.to_string()))?;
    build_input_stream(
        &device,
        supported.sample_format(),
        supported.into(),
        Speaker::You,
        tx,
        stop,
        paused,
        shared,
        true,
        None,
    )
    .map_err(CaptureError::MicStream)
}

fn open_system(
    host: &cpal::Host,
    tx: Sender<RawPacket>,
    stop: Arc<AtomicBool>,
    paused: Arc<AtomicBool>,
    shared: Arc<SharedCaptureState>,
    control_tx: Sender<ControlMsg>,
) -> Result<(Stream, String), CaptureError> {
    #[cfg(target_os = "macos")]
    {
        return open_system_macos(host, tx, stop, paused, shared, control_tx);
    }

    #[cfg(not(target_os = "macos"))]
    {
        // On Windows, building an input stream on an output device enables WASAPI loopback.
        let device = host
            .default_output_device()
            .ok_or_else(|| CaptureError::SystemConfig("no default output device".into()))?;
        let device_name = device_label(&device);
        let supported = device
            .default_output_config()
            .map_err(|e| CaptureError::SystemConfig(e.to_string()))?;
        let stream = build_input_stream(
            &device,
            supported.sample_format(),
            supported.into(),
            Speaker::Others,
            tx,
            stop,
            paused,
            shared,
            false,
            Some(control_tx),
        )
        .map_err(CaptureError::SystemStream)?;
        Ok((stream, device_name))
    }
}

fn device_label(device: &cpal::Device) -> String {
    device
        .description()
        .map(|d| d.name().to_string())
        .unwrap_or_else(|_| "output".into())
}

/// macOS: always force a Core Audio process tap. cpal alone skips the tap when the
/// default output also has inputs (AirPods / headsets), which is why speakers worked
/// but headphones did not.
#[cfg(target_os = "macos")]
fn open_system_macos(
    host: &cpal::Host,
    tx: Sender<RawPacket>,
    stop: Arc<AtomicBool>,
    paused: Arc<AtomicBool>,
    shared: Arc<SharedCaptureState>,
    control_tx: Sender<ControlMsg>,
) -> Result<(Stream, String), CaptureError> {
    let output = host
        .default_output_device()
        .ok_or_else(|| CaptureError::SystemConfig("no default output device".into()))?;
    let output_name = device_label(&output);

    // Prefer forced process-tap loopback so duplex headphone devices still capture
    // what is playing to them, not their built-in microphone.
    let loopback = crate::audio::macos_loopback::create_default_output_loopback()
        .map_err(CaptureError::SystemConfig)?;
    let aggregate_name = loopback.aggregate_name.clone();

    let device = host
        .devices()
        .map_err(|e| CaptureError::SystemConfig(e.to_string()))?
        .find(|d| device_label(d) == aggregate_name)
        .ok_or_else(|| {
            CaptureError::SystemConfig(format!(
                "loopback aggregate “{aggregate_name}” not visible to cpal"
            ))
        })?;

    let supported = device
        .default_input_config()
        .or_else(|_| device.default_output_config())
        .map_err(|e| CaptureError::SystemConfig(e.to_string()))?;

    let stream = build_input_stream(
        &device,
        supported.sample_format(),
        supported.into(),
        Speaker::Others,
        tx,
        stop,
        paused,
        shared.clone(),
        false,
        Some(control_tx),
    )
    .map_err(CaptureError::SystemStream)?;

    if let Ok(mut guard) = shared.system_loopback.lock() {
        *guard = Some(loopback);
    }

    Ok((stream, output_name))
}

fn build_input_stream(
    device: &cpal::Device,
    sample_format: SampleFormat,
    config: StreamConfig,
    speaker: Speaker,
    tx: Sender<RawPacket>,
    stop: Arc<AtomicBool>,
    paused: Arc<AtomicBool>,
    shared: Arc<SharedCaptureState>,
    is_mic: bool,
    control_tx: Option<Sender<ControlMsg>>,
) -> Result<Stream, String> {
    let sample_rate = config.sample_rate;
    let channels = config.channels;
    let control_tx = control_tx.map(Arc::new);

    let make_err_fn = || {
        let control_tx = control_tx.clone();
        move |err: cpal::Error| {
            eprintln!("audio stream error: {err}");
            if is_mic {
                return;
            }
            // Headphones plug/unplug and Bluetooth often invalidate the loopback stream.
            if matches!(
                err.kind(),
                ErrorKind::StreamInvalidated
                    | ErrorKind::DeviceNotAvailable
                    | ErrorKind::DeviceChanged
                    | ErrorKind::BackendError
            ) {
                if let Some(tx) = &control_tx {
                    let _ = tx.send(ControlMsg::RebuildSystem);
                }
            }
        }
    };

    let stream = match sample_format {
        SampleFormat::F32 => device
            .build_input_stream(
                config,
                {
                    let shared = shared.clone();
                    let stop = stop.clone();
                    let paused = paused.clone();
                    let tx = tx.clone();
                    let speaker = speaker.clone();
                    move |data: &[f32], _| {
                        if stop.load(Ordering::Relaxed) || paused.load(Ordering::Relaxed) {
                            return;
                        }
                        push_samples(
                            speaker.clone(),
                            data,
                            sample_rate,
                            channels,
                            &tx,
                            &shared,
                            is_mic,
                        );
                    }
                },
                make_err_fn(),
                None,
            )
            .map_err(|e| e.to_string())?,
        SampleFormat::I16 => device
            .build_input_stream(
                config,
                {
                    let shared = shared.clone();
                    let stop = stop.clone();
                    let paused = paused.clone();
                    let tx = tx.clone();
                    let speaker = speaker.clone();
                    move |data: &[i16], _| {
                        if stop.load(Ordering::Relaxed) || paused.load(Ordering::Relaxed) {
                            return;
                        }
                        let converted: Vec<f32> =
                            data.iter().map(|s| *s as f32 / i16::MAX as f32).collect();
                        push_samples(
                            speaker.clone(),
                            &converted,
                            sample_rate,
                            channels,
                            &tx,
                            &shared,
                            is_mic,
                        );
                    }
                },
                make_err_fn(),
                None,
            )
            .map_err(|e| e.to_string())?,
        SampleFormat::U16 => device
            .build_input_stream(
                config,
                {
                    let shared = shared.clone();
                    let stop = stop.clone();
                    let paused = paused.clone();
                    let tx = tx.clone();
                    let speaker = speaker.clone();
                    move |data: &[u16], _| {
                        if stop.load(Ordering::Relaxed) || paused.load(Ordering::Relaxed) {
                            return;
                        }
                        let converted: Vec<f32> = data
                            .iter()
                            .map(|s| (*s as f32 / u16::MAX as f32) * 2.0 - 1.0)
                            .collect();
                        push_samples(
                            speaker.clone(),
                            &converted,
                            sample_rate,
                            channels,
                            &tx,
                            &shared,
                            is_mic,
                        );
                    }
                },
                make_err_fn(),
                None,
            )
            .map_err(|e| e.to_string())?,
        other => return Err(format!("unsupported sample format: {other:?}")),
    };

    stream.play().map_err(|e| e.to_string())?;
    Ok(stream)
}

fn push_samples(
    speaker: Speaker,
    data: &[f32],
    sample_rate: u32,
    channels: u16,
    tx: &Sender<RawPacket>,
    shared: &SharedCaptureState,
    is_mic: bool,
) {
    let rms = rms(data);
    if let Ok(mut g) = shared.levels.lock() {
        if is_mic {
            g.0 = g.0 * 0.7 + rms * 0.3;
        } else {
            g.1 = g.1 * 0.7 + rms * 0.3;
        }
    }

    let _ = tx.send(RawPacket::Samples {
        speaker,
        samples: data.to_vec(),
        sample_rate,
        channels,
    });
}

fn process_packets(rx: Receiver<RawPacket>, segment_tx: Sender<AudioSegment>, stop: Arc<AtomicBool>) {
    let mut you = UtteranceBuf::new();
    let mut others = UtteranceBuf::new();
    let mut elapsed_you = 0.0_f64;
    let mut elapsed_others = 0.0_f64;
    let mut you_idle_ms = 0_u64;
    let mut others_idle_ms = 0_u64;

    while !stop.load(Ordering::SeqCst) {
        match rx.recv_timeout(Duration::from_millis(120)) {
            Ok(RawPacket::Samples {
                speaker,
                samples,
                sample_rate,
                channels,
            }) => {
                let mono = to_mono(&samples, channels as usize);
                let resampled = resample_linear(&mono, sample_rate, TARGET_RATE);

                match speaker {
                    Speaker::You => {
                        you_idle_ms = 0;
                        you.push(&resampled, &mut elapsed_you, Speaker::You, &segment_tx);
                    }
                    Speaker::Others | Speaker::Unknown => {
                        others_idle_ms = 0;
                        others.push(&resampled, &mut elapsed_others, Speaker::Others, &segment_tx);
                    }
                }
            }
            Err(crossbeam_channel::RecvTimeoutError::Timeout) => {
                // Only advance silence for a speaker that actually went idle.
                // Never invent silence while their packets are still flowing.
                you_idle_ms = you_idle_ms.saturating_add(120);
                others_idle_ms = others_idle_ms.saturating_add(120);
                let silence = vec![0.0_f32; (TARGET_RATE as f32 * 0.12) as usize];
                if you_idle_ms >= 200 {
                    you.push(&silence, &mut elapsed_you, Speaker::You, &segment_tx);
                }
                if others_idle_ms >= 200 {
                    others.push(&silence, &mut elapsed_others, Speaker::Others, &segment_tx);
                }
            }
            Err(crossbeam_channel::RecvTimeoutError::Disconnected) => break,
        }
    }
}

struct UtteranceBuf {
    samples: Vec<f32>,
    origin: f64,
    trailing_silence: usize,
    started: bool,
    /// Carry a short tail into the next segment for Whisper continuity.
    overlap_tail: Vec<f32>,
}

impl UtteranceBuf {
    fn new() -> Self {
        Self {
            samples: Vec::new(),
            origin: 0.0,
            trailing_silence: 0,
            started: false,
            overlap_tail: Vec::new(),
        }
    }

    fn push(
        &mut self,
        resampled: &[f32],
        elapsed: &mut f64,
        speaker: Speaker,
        tx: &Sender<AudioSegment>,
    ) {
        if resampled.is_empty() {
            return;
        }

        let quiet = rms(resampled) < SILENCE_RMS;
        if !self.started {
            if quiet {
                *elapsed += resampled.len() as f64 / TARGET_RATE as f64;
                return;
            }
            // Seed with overlap from the previous flush when available.
            if !self.overlap_tail.is_empty() {
                let overlap_secs = self.overlap_tail.len() as f64 / TARGET_RATE as f64;
                self.origin = (*elapsed - overlap_secs).max(0.0);
                self.samples.append(&mut self.overlap_tail);
            } else {
                self.origin = *elapsed;
            }
            self.started = true;
        }

        self.samples.extend_from_slice(resampled);
        *elapsed += resampled.len() as f64 / TARGET_RATE as f64;

        if quiet {
            self.trailing_silence += resampled.len();
        } else {
            self.trailing_silence = 0;
        }

        let total_secs = self.samples.len() as f32 / TARGET_RATE as f32;
        let silence_secs = self.trailing_silence as f32 / TARGET_RATE as f32;
        let speech_secs = total_secs - silence_secs;
        let hit_pause = silence_secs >= SILENCE_END_SECS && speech_secs >= MIN_UTTERANCE_SECS;
        let hit_max = total_secs >= MAX_UTTERANCE_SECS;

        if hit_pause || hit_max {
            self.flush(speaker, tx, hit_pause);
        }
    }

    fn flush(&mut self, speaker: Speaker, tx: &Sender<AudioSegment>, trim_silence: bool) {
        if self.samples.is_empty() {
            self.reset_soft();
            return;
        }

        let mut end = self.samples.len();
        if trim_silence {
            end = end.saturating_sub(self.trailing_silence);
        }
        if end == 0 {
            self.reset_soft();
            return;
        }

        let overlap = (TARGET_RATE as f32 * OVERLAP_SECS) as usize;
        let overlap_start = end.saturating_sub(overlap);
        self.overlap_tail = self.samples[overlap_start..end].to_vec();

        let chunk: Vec<f32> = self.samples.drain(..end).collect();
        self.samples.clear();
        let duration = chunk.len() as f64 / TARGET_RATE as f64;
        let t_start = self.origin;
        let t_end = t_start + duration;

        // Use speech-region energy, not the whole buffer average (silence tails
        // were already trimmed, but soft speech can still look quiet overall).
        if speech_energy(&chunk) >= SILENCE_RMS * 0.55 {
            let _ = tx.send(AudioSegment {
                speaker,
                samples: chunk,
                t_start,
                t_end,
            });
        }

        self.reset_soft();
    }

    fn reset_soft(&mut self) {
        self.samples.clear();
        self.trailing_silence = 0;
        self.started = false;
    }
}

fn to_mono(samples: &[f32], channels: usize) -> Vec<f32> {
    if channels <= 1 {
        return samples.to_vec();
    }
    samples
        .chunks(channels)
        .map(|frame| frame.iter().sum::<f32>() / channels as f32)
        .collect()
}

fn resample_linear(input: &[f32], from: u32, to: u32) -> Vec<f32> {
    if input.is_empty() || from == 0 {
        return Vec::new();
    }
    if from == to {
        return input.to_vec();
    }
    let ratio = to as f64 / from as f64;
    let out_len = ((input.len() as f64) * ratio).floor() as usize;
    let mut out = Vec::with_capacity(out_len);
    for i in 0..out_len {
        let src = i as f64 / ratio;
        let i0 = src.floor() as usize;
        let i1 = (i0 + 1).min(input.len() - 1);
        let t = (src - i0 as f64) as f32;
        out.push(input[i0] * (1.0 - t) + input[i1] * t);
    }
    out
}

fn rms(samples: &[f32]) -> f32 {
    if samples.is_empty() {
        return 0.0;
    }
    let sum: f32 = samples.iter().map(|s| s * s).sum();
    (sum / samples.len() as f32).sqrt()
}

fn speech_energy(samples: &[f32]) -> f32 {
    if samples.is_empty() {
        return 0.0;
    }
    // Peak of short-window RMS so quiet-but-real speech still ships.
    let window = (TARGET_RATE as usize / 10).max(160);
    let mut best = 0.0_f32;
    let mut i = 0;
    while i < samples.len() {
        let end = (i + window).min(samples.len());
        best = best.max(rms(&samples[i..end]));
        i += window;
    }
    best
}
