use std::f64::consts::PI;
use std::sync::mpsc;

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};

use crate::encoding;

/// Real-time audio engine that plays tones for bytes received via a channel.
///
/// Uses cpal to keep an ALSA output stream open. A state machine in the
/// audio callback generates sine-wave samples on the fly, transitioning
/// between Idle (silence), Tone (three-frequency chord), and Gap (silence
/// between tones).
pub struct AudioEngine {
    _stream: cpal::Stream,
}

/// State machine for the audio callback.
enum PlayState {
    /// No bytes queued — output silence.
    Idle,
    /// Playing a three-frequency chord for the current byte.
    Tone,
    /// Silent gap after a tone, before the next byte.
    Gap,
}

/// All mutable state accessed by the audio callback.
struct CallbackState {
    rx: mpsc::Receiver<u8>,
    state: PlayState,
    sample_rate: f64,
    tone_samples: usize,
    gap_samples: usize,
    fade_samples: usize,
    volume: f64,
    pos: usize,
    freqs: (f64, f64, f64),
}

impl CallbackState {
    fn next_sample(&mut self) -> f32 {
        match self.state {
            PlayState::Idle => match self.rx.try_recv() {
                Ok(byte) => {
                    self.start_tone(byte);
                    self.emit_tone_sample()
                }
                Err(_) => 0.0,
            },
            PlayState::Tone => {
                let s = self.emit_tone_sample();
                self.pos += 1;
                if self.pos >= self.tone_samples {
                    self.pos = 0;
                    self.state = PlayState::Gap;
                }
                s
            }
            PlayState::Gap => {
                self.pos += 1;
                if self.pos >= self.gap_samples {
                    match self.rx.try_recv() {
                        Ok(byte) => self.start_tone(byte),
                        Err(_) => self.state = PlayState::Idle,
                    }
                }
                0.0
            }
        }
    }

    fn start_tone(&mut self, byte: u8) {
        self.freqs = encoding::byte_to_freqs(byte);
        self.pos = 0;
        self.state = PlayState::Tone;
    }

    fn emit_tone_sample(&self) -> f32 {
        let t = self.pos as f64 / self.sample_rate;
        let two_pi = 2.0 * PI;
        let (f1, f2, f3) = self.freqs;

        let sample =
            (two_pi * f1 * t).sin() + (two_pi * f2 * t).sin() + (two_pi * f3 * t).sin();
        let sample = sample / 3.0;

        let envelope = if self.pos < self.fade_samples {
            self.pos as f64 / self.fade_samples as f64
        } else if self.pos >= self.tone_samples - self.fade_samples {
            (self.tone_samples - 1 - self.pos) as f64 / self.fade_samples as f64
        } else {
            1.0
        };

        (sample * envelope * self.volume) as f32
    }
}

impl AudioEngine {
    /// Start the audio engine. Returns the engine handle and a sender for
    /// submitting bytes to play.
    ///
    /// The engine keeps the audio device open and plays tones for each byte
    /// received on the returned sender. Drop the sender to signal shutdown.
    pub fn start(
        sample_rate: u32,
        tone_ms: u32,
        gap_ms: u32,
        volume: f32,
    ) -> Result<(Self, mpsc::Sender<u8>), String> {
        let host = cpal::default_host();
        let device = host
            .default_output_device()
            .ok_or("no audio output device found")?;

        eprintln!("Audio device: {}", device.name().unwrap_or_default());

        let supported = device
            .supported_output_configs()
            .map_err(|e| format!("failed to query audio configs: {e}"))?
            .find(|c| {
                c.channels() >= 1
                    && c.min_sample_rate().0 <= sample_rate
                    && c.max_sample_rate().0 >= sample_rate
                    && c.sample_format() == cpal::SampleFormat::F32
            })
            .ok_or_else(|| {
                format!("audio device does not support f32 output at {sample_rate} Hz")
            })?;

        let config = supported
            .with_sample_rate(cpal::SampleRate(sample_rate))
            .config();
        let channels = config.channels as usize;

        let (tx, rx) = mpsc::channel::<u8>();

        let ms_to_samples = |ms: u32| -> usize { (sample_rate as usize * ms as usize) / 1000 };

        let mut cb = CallbackState {
            rx,
            state: PlayState::Idle,
            sample_rate: sample_rate as f64,
            tone_samples: ms_to_samples(tone_ms),
            gap_samples: ms_to_samples(gap_ms),
            fade_samples: ms_to_samples(5), // 5ms fade
            volume: volume as f64,
            pos: 0,
            freqs: (0.0, 0.0, 0.0),
        };

        let stream = device
            .build_output_stream(
                &config,
                move |data: &mut [f32], _: &cpal::OutputCallbackInfo| {
                    // Fill buffer, duplicating mono to all channels
                    let mut i = 0;
                    while i < data.len() {
                        let s = cb.next_sample();
                        for ch in 0..channels {
                            data[i + ch] = s;
                        }
                        i += channels;
                    }
                },
                |err| {
                    eprintln!("Audio stream error: {err}");
                },
                None,
            )
            .map_err(|e| format!("failed to build audio stream: {e}"))?;

        stream
            .play()
            .map_err(|e| format!("failed to start audio stream: {e}"))?;

        eprintln!(
            "Audio engine started ({}Hz, {}ms tone, {}ms gap)",
            sample_rate, tone_ms, gap_ms
        );

        Ok((Self { _stream: stream }, tx))
    }
}
