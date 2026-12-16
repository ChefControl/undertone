//! Listens to the sound one app plays, through a Core Audio process tap, and
//! notices when someone talks into the microphone that app is using.
//! Audio stays in memory for about a second and is never stored.

use std::ffi::{CStr, c_void};
use std::mem::size_of;
use std::ptr::{NonNull, null, null_mut};

use block2::RcBlock;
use objc2::rc::Retained;
use objc2::runtime::{AnyObject, Bool};
use objc2::{AllocAnyThread, ClassType, class, msg_send};
use objc2_core_audio::*;
use objc2_core_audio_types::{AudioBufferList, AudioTimeStamp};
use objc2_core_foundation::{CFDictionary, CFString};
use objc2_foundation::{NSArray, NSDictionary, NSNumber, NSString};

use crate::voice::{self, VoiceDetector};

/// Which processes to listen to.
#[derive(Debug, PartialEq)]
pub enum Target {
    BundlePrefix(String),
    Pid(i32),
}

#[derive(Clone, Copy, Default, PartialEq, Debug)]
pub struct Streams {
    pub output_open: bool,
    pub mic_open: bool,
}

fn address(selector: AudioObjectPropertySelector) -> AudioObjectPropertyAddress {
    AudioObjectPropertyAddress {
        mSelector: selector,
        mScope: kAudioObjectPropertyScopeGlobal,
        mElement: kAudioObjectPropertyElementMain,
    }
}

fn read_u32(object: AudioObjectID, selector: AudioObjectPropertySelector) -> Option<u32> {
    let mut addr = address(selector);
    let mut value = 0u32;
    let mut size = size_of::<u32>() as u32;
    let status = unsafe {
        AudioObjectGetPropertyData(
            object,
            NonNull::from(&mut addr),
            0,
            null(),
            NonNull::from(&mut size),
            NonNull::from(&mut value).cast(),
        )
    };
    (status == 0).then_some(value)
}

fn read_string(object: AudioObjectID, selector: AudioObjectPropertySelector) -> Option<String> {
    let mut addr = address(selector);
    let mut value: *const CFString = null();
    let mut size = size_of::<*const CFString>() as u32;
    let status = unsafe {
        AudioObjectGetPropertyData(
            object,
            NonNull::from(&mut addr),
            0,
            null(),
            NonNull::from(&mut size),
            NonNull::from(&mut value).cast(),
        )
    };
    let value = NonNull::new(value.cast_mut()).filter(|_| status == 0)?;
    // Core Audio hands over ownership of the string.
    Some(unsafe { objc2_core_foundation::CFRetained::from_raw(value) }.to_string())
}

fn process_objects() -> Vec<AudioObjectID> {
    read_list(
        kAudioObjectSystemObject as AudioObjectID,
        address(kAudioHardwarePropertyProcessObjectList),
    )
}

fn read_list(object: AudioObjectID, mut addr: AudioObjectPropertyAddress) -> Vec<AudioObjectID> {
    let mut size = 0u32;
    unsafe {
        let addr = NonNull::from(&mut addr);
        if AudioObjectGetPropertyDataSize(object, addr, 0, null(), NonNull::from(&mut size)) != 0
            || size == 0
        {
            return Vec::new();
        }
        let mut list = vec![0; size as usize / size_of::<AudioObjectID>()];
        let data = NonNull::new_unchecked(list.as_mut_ptr()).cast();
        if AudioObjectGetPropertyData(object, addr, 0, null(), NonNull::from(&mut size), data) != 0
        {
            return Vec::new();
        }
        list.truncate(size as usize / size_of::<AudioObjectID>());
        list
    }
}

impl Target {
    fn find(&self) -> Vec<AudioObjectID> {
        let mut found: Vec<_> = process_objects()
            .into_iter()
            .filter(|&p| match self {
                Target::BundlePrefix(prefix) => read_string(p, kAudioProcessPropertyBundleID)
                    .is_some_and(|id| id.starts_with(prefix.as_str())),
                Target::Pid(pid) => read_u32(p, kAudioProcessPropertyPID) == Some(*pid as u32),
            })
            .collect();
        found.sort_unstable();
        found
    }
}

/// Runs on the real-time audio thread: no allocation, locks or logging.
unsafe fn push_to(ring: &voice::Ring, input: NonNull<AudioBufferList>) {
    unsafe {
        // The first stream is enough to hear a voice.
        let list = input.as_ref();
        let buffer = &list.mBuffers[0];
        if list.mNumberBuffers > 0 && !buffer.mData.is_null() {
            let count = buffer.mDataByteSize as usize / size_of::<f32>();
            let samples = std::slice::from_raw_parts(buffer.mData.cast::<f32>(), count);
            ring.push(samples, buffer.mNumberChannels as usize);
        }
    }
}

unsafe extern "C-unwind" fn on_audio(
    _device: AudioObjectID,
    _now: NonNull<AudioTimeStamp>,
    input: NonNull<AudioBufferList>,
    _input_time: NonNull<AudioTimeStamp>,
    _output: NonNull<AudioBufferList>,
    _output_time: NonNull<AudioTimeStamp>,
    _client: *mut c_void,
) -> i32 {
    unsafe { push_to(&voice::CLAUDE, input) };
    0
}

struct Tap {
    tap: AudioObjectID,
    device: AudioObjectID,
    proc_id: AudioDeviceIOProcID,
    voice: Option<VoiceDetector>,
}

fn check(what: &str, status: i32) -> Result<(), String> {
    if status == 0 { Ok(()) } else { Err(format!("{what} failed ({status})")) }
}

fn key(name: &CStr) -> Retained<NSString> {
    NSString::from_str(name.to_str().unwrap())
}

fn dict(entries: &[(&CStr, &AnyObject)]) -> Retained<NSDictionary<NSString, AnyObject>> {
    let keys: Vec<_> = entries.iter().map(|(k, _)| key(k)).collect();
    let keys: Vec<&NSString> = keys.iter().map(|k| &**k).collect();
    let values: Vec<&AnyObject> = entries.iter().map(|(_, v)| *v).collect();
    NSDictionary::from_slices(&keys, &values)
}

impl Tap {
    fn new(processes: &[AudioObjectID]) -> Result<Tap, String> {
        // Dropping a half-built Tap releases whatever was created so far.
        let mut this = Tap { tap: 0, device: 0, proc_id: None, voice: None };
        unsafe {
            let ids: Vec<_> = processes.iter().map(|&p| NSNumber::new_u32(p)).collect();
            let description = CATapDescription::initMonoMixdownOfProcesses(
                CATapDescription::alloc(),
                &NSArray::from_retained_slice(&ids),
            );
            description.setName(&NSString::from_str("Undertone"));
            description.setPrivate(true);
            description.setMuteBehavior(CATapMuteBehavior::Unmuted);
            check(
                "Creating the audio tap",
                AudioHardwareCreateProcessTap(Some(&description), &mut this.tap),
            )?;

            let yes = NSNumber::new_bool(true);
            let tap_uid = description.UUID().UUIDString();
            let sub_tap = dict(&[(kAudioSubTapUIDKey, tap_uid.as_super().as_super())]);
            let taps = NSArray::from_slice(&[&*sub_tap]);
            let uid = NSString::from_str(&format!("dev.undertone.{}", tap_uid));
            let name = NSString::from_str("Undertone listener");
            let settings = dict(&[
                (kAudioAggregateDeviceUIDKey, uid.as_super().as_super()),
                (kAudioAggregateDeviceNameKey, name.as_super().as_super()),
                (kAudioAggregateDeviceIsPrivateKey, yes.as_super().as_super().as_super()),
                // Sleep until the tapped app opens its output.
                (kAudioAggregateDeviceTapAutoStartKey, yes.as_super().as_super().as_super()),
                (kAudioAggregateDeviceTapListKey, taps.as_super().as_super()),
            ]);
            // NSDictionary and CFDictionary are the same object to the system.
            let settings = &*(Retained::as_ptr(&settings).cast::<CFDictionary>());
            check(
                "Creating the listening device",
                AudioHardwareCreateAggregateDevice(settings, NonNull::from(&mut this.device)),
            )?;
            let rate = sample_rate(this.device).ok_or("can't read the tap's sample rate")?;
            this.voice = Some(VoiceDetector::new(&voice::CLAUDE, rate, voice::CLAUDE_FAINT));
            check(
                "Attaching the listener",
                AudioDeviceCreateIOProcID(
                    this.device,
                    Some(on_audio),
                    null_mut(),
                    NonNull::from(&mut this.proc_id),
                ),
            )?;
            check("Starting the listener", AudioDeviceStart(this.device, this.proc_id))?;
        }
        Ok(this)
    }
}

impl Drop for Tap {
    fn drop(&mut self) {
        unsafe {
            if self.proc_id.is_some() {
                AudioDeviceStop(self.device, self.proc_id);
                AudioDeviceDestroyIOProcID(self.device, self.proc_id);
            }
            if self.device != 0 {
                AudioHardwareDestroyAggregateDevice(self.device);
            }
            if self.tap != 0 {
                AudioHardwareDestroyProcessTap(self.tap);
            }
        }
    }
}

/// The microphone the target app is recording from, opened only while it is.
struct Mic {
    device: AudioObjectID,
    proc_id: AudioDeviceIOProcID,
    voice: VoiceDetector,
}

fn input_address(selector: AudioObjectPropertySelector) -> AudioObjectPropertyAddress {
    AudioObjectPropertyAddress { mScope: kAudioObjectPropertyScopeInput, ..address(selector) }
}

unsafe extern "C-unwind" fn on_mic(
    _device: AudioObjectID,
    _now: NonNull<AudioTimeStamp>,
    input: NonNull<AudioBufferList>,
    _input_time: NonNull<AudioTimeStamp>,
    _output: NonNull<AudioBufferList>,
    _output_time: NonNull<AudioTimeStamp>,
    _client: *mut c_void,
) -> i32 {
    unsafe { push_to(&voice::MIC, input) };
    0
}

fn sample_rate(device: AudioObjectID) -> Option<f64> {
    let mut addr = address(kAudioDevicePropertyNominalSampleRate);
    let mut value = 0f64;
    let mut size = size_of::<f64>() as u32;
    let status = unsafe {
        AudioObjectGetPropertyData(
            device,
            NonNull::from(&mut addr),
            0,
            null(),
            NonNull::from(&mut size),
            NonNull::from(&mut value).cast(),
        )
    };
    (status == 0 && value > 0.0).then_some(value)
}

impl Mic {
    fn open(device: AudioObjectID) -> Result<Mic, String> {
        let rate = sample_rate(device).ok_or("can't read its sample rate")?;
        let mut this = Mic {
            device,
            proc_id: None,
            voice: VoiceDetector::new(&voice::MIC, rate, voice::MIC_FAINT),
        };
        unsafe {
            check(
                "Opening the microphone",
                AudioDeviceCreateIOProcID(
                    device,
                    Some(on_mic),
                    null_mut(),
                    NonNull::from(&mut this.proc_id),
                ),
            )?;
            check("Starting the microphone", AudioDeviceStart(device, this.proc_id))?;
        }
        Ok(this)
    }
}

impl Drop for Mic {
    fn drop(&mut self) {
        if self.proc_id.is_some() {
            unsafe {
                AudioDeviceStop(self.device, self.proc_id);
                AudioDeviceDestroyIOProcID(self.device, self.proc_id);
            }
        }
    }
}

#[link(name = "AVFoundation", kind = "framework")]
unsafe extern "C" {}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum MicPermission {
    NotAsked,
    Denied,
    Granted,
}

pub fn mic_permission() -> MicPermission {
    // "soun" is AVMediaTypeAudio.
    let status: isize = unsafe {
        msg_send![class!(AVCaptureDevice), authorizationStatusForMediaType: &*NSString::from_str("soun")]
    };
    match status {
        0 => MicPermission::NotAsked,
        3 => MicPermission::Granted,
        _ => MicPermission::Denied,
    }
}

pub fn ask_for_mic() {
    let done = RcBlock::new(|_granted: Bool| {});
    unsafe {
        let _: () = msg_send![
            class!(AVCaptureDevice),
            requestAccessForMediaType: &*NSString::from_str("soun"),
            completionHandler: &*done
        ];
    }
}

pub struct Listener {
    target: Target,
    processes: Vec<AudioObjectID>,
    tap: Option<Tap>,
    mic: Option<Mic>,
    /// The mic last tried, so a failure isn't retried several times a second.
    mic_device: Option<AudioObjectID>,
}

impl Listener {
    pub fn new(target: Target) -> Self {
        Listener { target, processes: Vec::new(), tap: None, mic: None, mic_device: None }
    }

    /// Follows the target as its processes come and go.
    /// Returns a line for the log when something changed.
    pub fn refresh(&mut self) -> Option<String> {
        let found = self.target.find();
        if found == self.processes {
            return None;
        }
        self.tap = None;
        self.processes = found;
        if self.processes.is_empty() {
            return Some("target has no audio process".into());
        }
        Some(match Tap::new(&self.processes) {
            Ok(tap) => {
                self.tap = Some(tap);
                format!("listening to {} audio process(es)", self.processes.len())
            }
            Err(e) => e,
        })
    }

    /// Opens the target's microphone while the target has it open and `wanted`.
    /// Returns a line for the log when something changed.
    pub fn refresh_mic(&mut self, wanted: bool) -> Option<String> {
        let device = self
            .processes
            .iter()
            .filter(|&&p| wanted && read_u32(p, kAudioProcessPropertyIsRunningInput) == Some(1))
            .find_map(|&p| {
                read_list(p, input_address(kAudioProcessPropertyDevices)).first().copied()
            });
        if device == self.mic_device {
            return None;
        }
        self.mic = None;
        self.mic_device = device;
        let Some(device) = device else { return Some("mic: stopped listening".into()) };
        let name = read_string(device, kAudioObjectPropertyName).unwrap_or_default();
        Some(match Mic::open(device) {
            Ok(mic) => {
                self.mic = Some(mic);
                format!("mic: listening to {name}")
            }
            Err(e) => format!("mic: {name}: {e}"),
        })
    }

    /// Voice score and loudest sample from the microphone since the last call.
    /// `None` while it's closed.
    pub fn take_mic(&mut self) -> Option<(f32, f32)> {
        self.mic.as_mut().map(|mic| mic.voice.poll())
    }

    pub fn is_listening(&self) -> bool {
        self.tap.is_some()
    }

    /// Voice score and loudest sample from the target since the last call.
    pub fn take_output(&mut self) -> (f32, f32) {
        let voice = self.tap.as_mut().and_then(|tap| tap.voice.as_mut());
        voice.map_or((0.0, 0.0), VoiceDetector::poll)
    }

    pub fn streams(&self) -> Streams {
        let any = |selector| self.processes.iter().any(|&p| read_u32(p, selector) == Some(1));
        Streams {
            output_open: any(kAudioProcessPropertyIsRunningOutput),
            mic_open: any(kAudioProcessPropertyIsRunningInput),
        }
    }
}
