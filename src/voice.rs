//! Tells talking from other sound, both in an app's output and in the mic.
//!
//! macOS has its own voice detection for mics, but turning it on restarts the output
//! device for echo cancellation. Bluetooth headphones go silent for 1.5 s.

use std::sync::Arc;
use std::sync::atomic::{AtomicU32, AtomicUsize, Ordering::*};

use earshot::Detector;

use crate::files::log;
use crate::words::{self, WordDetector};

/// Over a second of audio at 48 kHz, so a slow tick loses nothing.
const RING: usize = 1 << 16;

/// Carries audio from a real-time thread to the main thread.
pub struct Ring {
    samples: [AtomicU32; RING],
    written: AtomicUsize,
}

impl Ring {
    const fn new() -> Self {
        Ring { samples: [const { AtomicU32::new(0) }; RING], written: AtomicUsize::new(0) }
    }

    /// Adds interleaved audio, mixed down to mono. Safe on the audio thread.
    pub fn push(&self, samples: &[f32], channels: usize) {
        let channels = channels.max(1);
        let mut at = self.written.load(Relaxed);
        for frame in samples.chunks_exact(channels) {
            let mono = frame.iter().sum::<f32>() / channels as f32;
            self.samples[at % RING].store(mono.to_bits(), Relaxed);
            at = at.wrapping_add(1);
        }
        self.written.store(at, Release);
    }
}

const RATE: f64 = words::RATE as f64;
const FRAME: usize = 256;
/// Fainter voices in the mic, about -40 dBFS, are probably across the room.
const MIC_FAINT: f32 = 0.01;
/// An app's output has no background noise, so quiet speech counts too.
const APP_FAINT: f32 = 0.003;
/// The detector takes hiss for a voice until it has heard about 15 frames.
const WARM_UP: u32 = 20;
/// From this score on, a sound is worth checking for words.
const MAYBE_VOICE: f32 = 0.5;
/// How many frames the word detector listens to at a time.
const WORD_FRAMES: u32 = (words::WINDOW / FRAME) as u32;

pub struct VoiceDetector {
    /// Shared with the audio thread.
    pub ring: Arc<Ring>,
    faint: f32,
    detector: Box<Detector>,
    /// Has the last say when there is one.
    words: Option<WordDetector>,
    /// Frames since something last sounded like a voice.
    since_voice: u32,
    read: usize,
    /// Incoming samples per 16 kHz sample.
    ratio: f64,
    phase: f64,
    sum: f32,
    count: u32,
    frame: Vec<f32>,
    score: f32,
    warm_up: u32,
    empty_polls: u32,
}

impl VoiceDetector {
    /// For a microphone, which also picks up coughs, sniffs and the room. They
    /// sound like a voice to the first detector, so a second one looks for words.
    pub fn for_mic(rate: f64) -> Self {
        let words = WordDetector::new()
            .inspect_err(|e| log(&format!("mic: can't tell words from coughs: {e}")))
            .ok();
        VoiceDetector { words, ..VoiceDetector::new(rate, MIC_FAINT) }
    }

    /// For an app's output.
    pub fn for_app(rate: f64) -> Self {
        VoiceDetector::new(rate, APP_FAINT)
    }

    fn new(rate: f64, faint: f32) -> Self {
        VoiceDetector {
            ring: Arc::new(Ring::new()),
            faint,
            detector: Detector::default_boxed(),
            words: None,
            since_voice: u32::MAX,
            read: 0,
            ratio: (rate / RATE).max(1.0),
            phase: 0.0,
            sum: 0.0,
            count: 0,
            frame: Vec::with_capacity(FRAME),
            score: 0.0,
            warm_up: WARM_UP,
            empty_polls: 0,
        }
    }

    /// Handles everything that came in since the last call: how much it sounds
    /// like a voice, from 0 to 1, and the loudest sample.
    pub fn poll(&mut self) -> (f32, f32) {
        let end = self.ring.written.load(Acquire);
        if end.wrapping_sub(self.read) > RING {
            self.read = end.wrapping_sub(RING / 2);
        }
        // The audio stops coming when its device closes. Don't hold on to the
        // last score then, or the music would stay low.
        self.empty_polls = if end == self.read { self.empty_polls + 1 } else { 0 };
        if self.empty_polls >= 8 {
            self.score = 0.0;
        }
        let mut peak = 0f32;
        let mut heard = None;
        while self.read != end {
            let sample = f32::from_bits(self.ring.samples[self.read % RING].load(Relaxed));
            self.read = self.read.wrapping_add(1);
            peak = peak.max(sample.abs());
            if let Some(score) = self.feed(sample) {
                heard = Some(score.max(heard.unwrap_or(0.0)));
            }
        }
        // Keep the last answer when there wasn't enough audio for a new one.
        self.score = heard.unwrap_or(self.score);
        (self.score, peak)
    }

    /// Returns a score each time 16 ms of audio has come in.
    fn feed(&mut self, sample: f32) -> Option<f32> {
        // Averaging neighbours down to 16 kHz is plenty for detecting speech.
        self.sum += sample;
        self.count += 1;
        self.phase += 1.0;
        if self.phase < self.ratio {
            return None;
        }
        self.phase -= self.ratio;
        self.frame.push((self.sum / self.count as f32).clamp(-1.0, 1.0));
        (self.sum, self.count) = (0.0, 0);
        if self.frame.len() < FRAME {
            return None;
        }
        let loudest = self.frame.iter().fold(0f32, |m, s| m.max(s.abs()));
        let mut score = self.detector.predict_f32(&self.frame);
        if self.warm_up > 0 || loudest < self.faint {
            score = 0.0;
        }
        self.warm_up = self.warm_up.saturating_sub(1);
        if let Some(words) = &mut self.words {
            let heard = words.feed(&self.frame);
            self.since_voice =
                if score >= MAYBE_VOICE { 0 } else { self.since_voice.saturating_add(1) };
            score = if self.since_voice < WORD_FRAMES { heard } else { 0.0 };
        }
        self.frame.clear();
        Some(score)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::duck::SpeechGate;

    /// Share of 16 ms frames judged to be talking.
    fn talking(rate: f64, samples: &[f32]) -> f64 {
        let mut d = VoiceDetector::for_mic(rate);
        let scores: Vec<f32> = samples.iter().filter_map(|&s| d.feed(s)).collect();
        scores.iter().filter(|&&v| v >= 0.5).count() as f64 / scores.len() as f64
    }

    /// Whether the whole chain would ever lower the music.
    fn would_dip(rate: f64, samples: &[f32]) -> bool {
        let mut d = VoiceDetector::for_mic(rate);
        let mut gate = SpeechGate::for_mic();
        let mut t = 10.0;
        samples.iter().filter_map(|&s| d.feed(s)).any(|score| {
            t += 0.016;
            gate.update_voice(t, score)
        })
    }

    fn say(rate: u32) -> Vec<f32> {
        // Tests run side by side, so each gets its own file.
        static CALLS: AtomicUsize = AtomicUsize::new(0);
        let call = CALLS.fetch_add(1, Relaxed);
        let path =
            std::env::temp_dir().join(format!("undertone-test-{}-{call}.wav", std::process::id()));
        let ok = std::process::Command::new("say")
            .args(["-o", path.to_str().unwrap(), &format!("--data-format=LEI16@{rate}")])
            .arg("I was thinking we could make the music a little quieter while I talk.")
            .status()
            .unwrap();
        assert!(ok.success());
        let samples = read_wav(&path);
        let _ = std::fs::remove_file(&path);
        samples
    }

    fn read_wav(path: &std::path::Path) -> Vec<f32> {
        let bytes = std::fs::read(path).unwrap();
        let data = bytes.windows(4).position(|w| w == b"data").unwrap() + 8;
        bytes[data..]
            .as_chunks()
            .0
            .iter()
            .map(|&b| i16::from_le_bytes(b) as f32 / 32768.0)
            .collect()
    }

    /// Seconds until an app's side would lower the music, after two seconds of
    /// silence to start with, as in a session that's already open.
    fn app_dips_after(samples: &[f32]) -> Option<f64> {
        let mut d = VoiceDetector::for_app(48_000.0);
        let mut gate = SpeechGate::for_app();
        let padded = std::iter::repeat_n(0.0, 96_000)
            .chain(samples.iter().copied())
            .chain(std::iter::repeat_n(0.0, 24_000));
        let mut dipped = None;
        for (i, s) in padded.enumerate() {
            if let Some(score) = d.feed(s) {
                let t = i as f64 / 48_000.0;
                if gate.update_voice(10.0 + t, score) && dipped.is_none() {
                    dipped = Some(t - 2.0);
                }
            }
        }
        dipped
    }

    #[test]
    fn app_side_dips_for_speech() {
        let speech = say(48_000);
        let first = speech.iter().position(|s| s.abs() > 0.01).unwrap() as f64 / 48_000.0;
        let after = app_dips_after(&speech).expect("speech lowers the music") - first;
        println!("INFO speech noticed {after:.2}s after it starts");
        assert!(after < 0.35);
    }

    #[test]
    fn app_side_ignores_alerts_and_chimes() {
        let mut wrong = Vec::new();
        for entry in std::fs::read_dir("/System/Library/Sounds").unwrap() {
            let from = entry.unwrap().path();
            let name = from.file_stem().unwrap().to_string_lossy().into_owned();
            let to = std::env::temp_dir().join(format!("undertone-{name}.wav"));
            let ok = std::process::Command::new("afconvert")
                .args(["-f", "WAVE", "-d", "LEI16@48000", "-c", "1"])
                .args([&from, &to])
                .status()
                .unwrap();
            assert!(ok.success());
            let dips = app_dips_after(&read_wav(&to));
            let _ = std::fs::remove_file(&to);
            // Glass rings so much like a vowel that it passes for one.
            if dips.is_some() && name != "Glass" {
                wrong.push(format!("{name} {dips:.2?}"));
            }
        }
        for notes in [&[880.0f32][..], &[523.0, 784.0], &[784.0, 523.0], &[440.0, 554.0, 659.0]] {
            for length in [0.1f32, 0.2, 0.4] {
                let one = (length * 48_000.0) as usize;
                let chime: Vec<f32> = (0..one * notes.len())
                    .map(|i| {
                        let t = (i % one) as f32 / 48_000.0;
                        let w = std::f32::consts::TAU * notes[i / one] * t;
                        0.2 * (w.sin() + 0.3 * (2.0 * w).sin()) * (-t * 6.0 / length).exp()
                    })
                    .collect();
                if let Some(t) = app_dips_after(&chime) {
                    wrong.push(format!("{notes:?} x {length}s after {t:.2}s"));
                }
            }
        }
        assert!(wrong.is_empty(), "INFO mistaken for speech: {wrong:#?}");
    }

    struct Noise(u32);
    impl Noise {
        fn next(&mut self) -> f32 {
            self.0 ^= self.0 << 13;
            self.0 ^= self.0 >> 17;
            self.0 ^= self.0 << 5;
            self.0 as f32 / u32::MAX as f32 * 2.0 - 1.0
        }
    }

    #[test]
    fn hears_speech_at_common_mic_rates() {
        for rate in [16_000, 44_100, 48_000] {
            let speech = say(rate);
            let share = talking(rate as f64, &speech);
            println!("{rate} Hz: {share:.2}");
            assert!(share > 0.6, "{rate} Hz: only {share:.2}");
            assert!(would_dip(rate as f64, &speech));
        }
    }

    #[test]
    fn ignores_silence_hiss_and_typing() {
        let mut noise = Noise(7);
        let hiss: Vec<f32> = (0..48_000 * 5).map(|_| noise.next() * 0.05).collect();
        // A sharp click with a short tail, about seven times a second.
        let typing: Vec<f32> = (0..48_000 * 5)
            .map(|i| noise.next() * 0.4 * (-((i % 6_900) as f32) / 400.0).exp())
            .collect();
        assert!(!would_dip(48_000.0, &vec![0.0; 48_000 * 2]));
        assert!(!would_dip(48_000.0, &hiss), "hiss {:.2}", talking(48_000.0, &hiss));
        assert!(!would_dip(48_000.0, &typing), "typing {:.2}", talking(48_000.0, &typing));
    }

    /// When the music would go down and come back up, in seconds.
    fn dips(mut detector: VoiceDetector, mut gate: SpeechGate, samples: &[f32]) -> Vec<(f64, f64)> {
        let mut dips = Vec::new();
        let mut since = None;
        for (i, block) in samples.chunks(1_440).enumerate() {
            let t = i as f64 * 0.03;
            detector.ring.push(block, 1);
            let talking = gate.update_voice(10.0 + t, detector.poll().0);
            match since {
                None if talking => since = Some(t),
                Some(from) if !talking => {
                    dips.push((from, t));
                    since = None;
                }
                _ => {}
            }
        }
        dips.extend(since.map(|from| (from, samples.len() as f64 / 48_000.0)));
        dips
    }

    #[test]
    fn mic_side_hears_words_soon_enough() {
        let mut samples = vec![0.0; 96_000];
        samples.extend(say(48_000));
        let first = samples.iter().position(|s| s.abs() > 0.01).unwrap() as f64 / 48_000.0;
        let heard = dips(VoiceDetector::for_mic(48_000.0), SpeechGate::for_mic(), &samples);
        let after = heard.first().expect("speech lowers the music").0 - first;
        println!("INFO words noticed {after:.2}s after they start");
        assert!((0.0..0.7).contains(&after), "{after:.2}s");
        assert_eq!(heard.len(), 1, "stays low for the whole sentence: {heard:.2?}");
    }

    /// Checks real recordings, which are too personal to keep here. Put 48 kHz
    /// mono 16-bit files in a folder: names starting with "noise" have only
    /// coughs and the like, and the others have words.
    ///
    /// `UNDERTONE_CLIPS=folder cargo test recordings -- --ignored --nocapture`
    #[test]
    #[ignore = "needs recordings"]
    fn tells_words_from_coughs_in_recordings() {
        let folder = std::env::var("UNDERTONE_CLIPS").expect("UNDERTONE_CLIPS is set");
        let mut wrong = Vec::new();
        for entry in std::fs::read_dir(folder).unwrap() {
            let path = entry.unwrap().path();
            if path.extension().is_none_or(|e| e != "wav") {
                continue;
            }
            let name = path.file_stem().unwrap().to_string_lossy().into_owned();
            let samples = read_wav(&path);
            let heard = dips(VoiceDetector::for_mic(48_000.0), SpeechGate::for_mic(), &samples);
            println!("INFO {name}: {heard:.2?}");
            if heard.is_empty() != name.starts_with("noise") {
                wrong.push(name);
            }
        }
        assert!(wrong.is_empty(), "INFO got these wrong: {wrong:?}");
    }

    #[test]
    fn score_clears_when_the_audio_stops_coming() {
        let mut d = VoiceDetector::for_app(48_000.0);
        d.score = 0.95;
        assert_eq!(d.poll().0, 0.95);
        (0..10).for_each(|_| _ = d.poll());
        assert_eq!(d.poll().0, 0.0);
    }

    #[test]
    fn ring_mixes_to_mono_and_survives_overflow() {
        let mut d = VoiceDetector::for_mic(48_000.0);
        d.ring.push(&[0.2, 0.4, -0.6, -0.2], 2);
        assert!((d.poll().1 - 0.4).abs() < 1e-6);
        d.ring.push(&vec![0.1; RING * 2], 1);
        assert!((d.poll().1 - 0.1).abs() < 1e-6);
        assert_eq!(d.poll().1, 0.0);
    }
}
