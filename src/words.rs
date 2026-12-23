//! Tells words from coughs, throat clearing and other noises people make, with
//! the sound classifier that comes with macOS. It runs on this Mac and says what
//! kind of sound it hears, never what was said.

use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};

use objc2::rc::Retained;
use objc2::runtime::{AnyObject, NSObject, NSObjectProtocol, ProtocolObject};
use objc2::{AllocAnyThread, DefinedClass, define_class, msg_send};
use objc2_avf_audio::{AVAudioFormat, AVAudioPCMBuffer};
use objc2_core_media::CMTime;
use objc2_foundation::{NSError, ns_string};
use objc2_sound_analysis::*;

/// Samples per second it takes.
pub const RATE: usize = 16_000;
/// How much it listens to at a time: half a second, the shortest it can do.
pub const WINDOW: usize = RATE / 2;
/// How much new audio it waits for before it looks again, about 0.1 s.
const STEP: usize = 1_536;
/// At this score for a cough or the like, it isn't speech, even if it's a bit
/// like speech too.
const NOISE: f64 = 0.3;

define_class!(
    // SAFETY: NSObject has no subclassing requirements, and this has no Drop.
    #[unsafe(super(NSObject))]
    #[ivars = Arc<AtomicU32>]
    struct Observer;

    unsafe impl NSObjectProtocol for Observer {}

    unsafe impl SNResultsObserving for Observer {
        #[unsafe(method(request:didProduceResult:))]
        fn heard(&self, _: &ProtocolObject<dyn SNRequest>, result: &ProtocolObject<dyn SNResult>) {
            let result: &AnyObject = result.as_ref();
            if let Some(result) = result.downcast_ref::<SNClassificationResult>() {
                self.ivars().store(speech_score(result).to_bits(), Relaxed);
            }
        }

        #[unsafe(method(request:didFailWithError:))]
        fn failed(&self, _: &ProtocolObject<dyn SNRequest>, _: &NSError) {
            // Don't hold on to the last score, or the music would stay low.
            self.ivars().store(0, Relaxed);
        }
    }
);

fn speech_score(result: &SNClassificationResult) -> f32 {
    let score = |name| unsafe {
        result.classificationForIdentifier(name).map_or(0.0, |found| found.confidence())
    };
    let noises =
        [ns_string!("cough"), ns_string!("sneeze"), ns_string!("hiccup"), ns_string!("burp")];
    if noises.into_iter().any(|name| score(name) >= NOISE) {
        return 0.0;
    }
    score(ns_string!("speech")) as f32
}

pub struct WordDetector {
    analyzer: Retained<SNAudioStreamAnalyzer>,
    format: Retained<AVAudioFormat>,
    /// The analyzer doesn't promise to keep it alive.
    _observer: Retained<Observer>,
    score: Arc<AtomicU32>,
    waiting: Vec<f32>,
    position: i64,
}

impl WordDetector {
    pub fn new() -> Result<Self, String> {
        let score = Arc::new(AtomicU32::new(0));
        let observer = Observer::alloc().set_ivars(score.clone());
        let observer: Retained<Observer> = unsafe { msg_send![super(observer), init] };
        let explain = |e: Retained<NSError>| e.localizedDescription().to_string();
        unsafe {
            let format = AVAudioFormat::initStandardFormatWithSampleRate_channels(
                AVAudioFormat::alloc(),
                RATE as f64,
                1,
            )
            .ok_or("no audio format")?;
            let request = SNClassifySoundRequest::initWithClassifierIdentifier_error(
                SNClassifySoundRequest::alloc(),
                SNClassifierIdentifierVersion1.ok_or("no sound classifier")?,
            )
            .map_err(explain)?;
            request.setWindowDuration(CMTime::new(WINDOW as i64, RATE as i32));
            request.setOverlapFactor(1.0 - STEP as f64 / WINDOW as f64);
            let analyzer =
                SNAudioStreamAnalyzer::initWithFormat(SNAudioStreamAnalyzer::alloc(), &format);
            analyzer
                .addRequest_withObserver_error(
                    ProtocolObject::from_ref(&*request),
                    ProtocolObject::from_ref(&*observer),
                )
                .map_err(explain)?;
            Ok(WordDetector {
                analyzer,
                format,
                _observer: observer,
                score,
                waiting: Vec::with_capacity(STEP),
                position: 0,
            })
        }
    }

    /// Takes in mono audio at `RATE`. Returns how much the last half second
    /// sounds like words, from 0 to 1.
    pub fn feed(&mut self, samples: &[f32]) -> f32 {
        self.waiting.extend_from_slice(samples);
        if self.waiting.len() >= STEP {
            self.analyze();
            self.waiting.clear();
        }
        f32::from_bits(self.score.load(Relaxed))
    }

    fn analyze(&mut self) {
        let length = self.waiting.len();
        unsafe {
            let Some(buffer) = AVAudioPCMBuffer::initWithPCMFormat_frameCapacity(
                AVAudioPCMBuffer::alloc(),
                &self.format,
                length as u32,
            ) else {
                return;
            };
            let channels = buffer.floatChannelData();
            if channels.is_null() {
                return;
            }
            // The buffer has one channel with room for `length` samples.
            self.waiting.as_ptr().copy_to_nonoverlapping((*channels).as_ptr(), length);
            buffer.setFrameLength(length as u32);
            self.analyzer.analyzeAudioBuffer_atAudioFramePosition(&buffer, self.position);
        }
        self.position += length as i64;
    }
}
