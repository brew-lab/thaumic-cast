//! Core Audio: its properties and processes, and one tap with all it needs.
//!
//! The app also starts on macOS 12, which has no taps. Nothing here may name
//! the two functions that make and destroy one, or that macOS would refuse the
//! whole program: they are looked up as it runs. CI checks it.

use std::ffi::{c_void, CStr};
use std::mem::{size_of, MaybeUninit};
use std::ptr::{null, null_mut, NonNull};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock, PoisonError, Weak};
use std::thread::Thread;
use std::time::{Duration, Instant};

use objc2::rc::Retained;
use objc2::runtime::{AnyClass, AnyObject};
use objc2::AnyThread;
use objc2_core_audio::*;
use objc2_core_audio_types::{
    kAudioFormatFlagIsFloat, kAudioFormatFlagIsNonInterleaved, AudioBufferList,
    AudioStreamBasicDescription, AudioTimeStamp, AudioTimeStampFlags,
};
use objc2_core_foundation::CFDictionary;
use objc2_foundation::{
    NSArray, NSDictionary, NSNumber, NSOperatingSystemVersion, NSProcessInfo, NSString, NSUUID,
};
use thaumic_core::capture::CaptureError;

use super::cast::Told;
use super::ring::Ring;
use super::status::{ok, Failed};
use crate::apps::AudioProcess;
use crate::steady::{CHANNELS, PACKET_FRAMES, SAMPLE_RATE};

type CreateTap = unsafe extern "C-unwind" fn(*const CATapDescription, *mut AudioObjectID) -> i32;
type DestroyTap = unsafe extern "C-unwind" fn(AudioObjectID) -> i32;
const CREATE_TAP: &CStr = c"AudioHardwareCreateProcessTap";
const DESTROY_TAP: &CStr = c"AudioHardwareDestroyProcessTap";

const SYSTEM: AudioObjectID = kAudioObjectSystemObject as AudioObjectID;

/// The frames of a block that are asked for: as many as core plays at a time.
const BLOCK: u32 = PACKET_FRAMES as u32;

/// Whether this Mac can tap apps. macOS 14 has the functions, but does not
/// convert between rates there.
pub(crate) fn is_available() -> bool {
    is_macos(15)
        && AnyClass::get(c"CATapDescription").is_some()
        // SAFETY: the types are those of the header.
        && unsafe { found::<CreateTap>(CREATE_TAP) }.is_some()
        && unsafe { found::<DestroyTap>(DESTROY_TAP) }.is_some()
}

/// Whether a tap that goes silent stays so until [`Tap::revive`]. macOS 15 gets
/// there by itself and as soon, while most revivals cut into the sound there.
/// macOS 26 calls itself 16 in a program that was built with an older SDK.
pub(super) fn taps_stay_silent() -> bool {
    is_macos(16)
}

/// Whether this is that version of macOS or a later one.
fn is_macos(major: isize) -> bool {
    let version = NSOperatingSystemVersion {
        majorVersion: major,
        minorVersion: 0,
        patchVersion: 0,
    };
    NSProcessInfo::processInfo().isOperatingSystemAtLeastVersion(version)
}

/// Looks a C function up by its name.
///
/// # Safety
///
/// `F` must be a function pointer of that function's type.
unsafe fn found<F: Copy>(name: &CStr) -> Option<F> {
    const { assert!(size_of::<F>() == size_of::<*mut c_void>()) };
    let function = unsafe { libc::dlsym(libc::RTLD_DEFAULT, name.as_ptr()) };
    (!function.is_null()).then(|| unsafe { std::mem::transmute_copy(&function) })
}

/// The process that macOS holds responsible for `pid`, as for a permission. It
/// is in no public header. Without it, Safari has no sound.
pub(crate) fn responsible_for(pid: u32) -> Option<u32> {
    type Ask = unsafe extern "C" fn(libc::pid_t) -> libc::pid_t;
    // Looked up once: each cast asks for some hundred processes every second.
    static ASK: OnceLock<Option<Ask>> = OnceLock::new();
    // SAFETY: others call it with this type: a process in, a process out.
    let ask = ASK.get_or_init(|| unsafe { found(c"responsibility_get_pid_responsible_for_pid") });
    let responsible = unsafe { (*ask)?(pid as libc::pid_t) };
    u32::try_from(responsible).ok().filter(|pid| *pid > 0)
}

// ─── Properties ─────────────────────────────────────────────────────────────

fn address(selector: AudioObjectPropertySelector) -> AudioObjectPropertyAddress {
    AudioObjectPropertyAddress {
        mSelector: selector,
        mScope: kAudioObjectPropertyScopeGlobal,
        mElement: kAudioObjectPropertyElementMain,
    }
}

/// Reads a property.
///
/// # Safety
///
/// `T` must be the plain type that Core Audio gives for `selector`.
pub(super) unsafe fn get<T: Copy>(
    object: AudioObjectID,
    selector: AudioObjectPropertySelector,
) -> Result<T, Failed> {
    let mut size = size_of::<T>() as u32;
    let mut value = MaybeUninit::<T>::uninit();
    // SAFETY: the buffer is of the size given, and read only if it was filled.
    unsafe {
        let status = AudioObjectGetPropertyData(
            object,
            NonNull::from(&mut address(selector)),
            0,
            null(),
            NonNull::from(&mut size),
            NonNull::from(&mut value).cast(),
        );
        ok("AudioObjectGetPropertyData", status)?;
        if size as usize != size_of::<T>() {
            return Err(Failed {
                call: "AudioObjectGetPropertyData, by its size,",
                status: size as i32,
            });
        }
        Ok(value.assume_init())
    }
}

/// Writes a property.
///
/// # Safety
///
/// `T` must be the plain type that Core Audio takes for `selector`.
pub(super) unsafe fn set<T>(
    object: AudioObjectID,
    selector: AudioObjectPropertySelector,
    value: &T,
) -> Result<(), Failed> {
    // SAFETY: the value is of the size given.
    let status = unsafe {
        AudioObjectSetPropertyData(
            object,
            NonNull::from(&mut address(selector)),
            0,
            null(),
            size_of::<T>() as u32,
            NonNull::from(value).cast(),
        )
    };
    ok("AudioObjectSetPropertyData", status)
}

/// Reads one of the system's lists of objects.
pub(super) fn objects(selector: AudioObjectPropertySelector) -> Result<Vec<AudioObjectID>, Failed> {
    let mut address = address(selector);
    let mut size = 0;
    // SAFETY: the lists hold AudioObjectIDs, and the size is the buffer's.
    unsafe {
        let status = AudioObjectGetPropertyDataSize(
            SYSTEM,
            NonNull::from(&mut address),
            0,
            null(),
            NonNull::from(&mut size),
        );
        ok("AudioObjectGetPropertyDataSize", status)?;
        let mut list = vec![0; size as usize / size_of::<AudioObjectID>()];
        let status = AudioObjectGetPropertyData(
            SYSTEM,
            NonNull::from(&mut address),
            0,
            null(),
            NonNull::from(&mut size),
            NonNull::from(list.as_mut_slice()).cast(),
        );
        ok("AudioObjectGetPropertyData", status)?;
        // It can have shrunk between the two questions.
        list.truncate(size as usize / size_of::<AudioObjectID>());
        Ok(list)
    }
}

/// Reads a text.
pub(super) fn text(
    object: AudioObjectID,
    selector: AudioObjectPropertySelector,
) -> Result<String, Failed> {
    // SAFETY: a text is a CFString that is ours to release. It is an NSString
    // as well.
    let text = unsafe { Retained::from_raw(get::<*mut NSString>(object, selector)?) };
    text.map(|text| text.to_string()).ok_or(Failed {
        call: "AudioObjectGetPropertyData, without a text,",
        status: 0,
    })
}

/// Whether a process has an output running, whatever it plays there.
pub(super) fn has_output(process: AudioObjectID) -> bool {
    // SAFETY: the type is that of the header.
    let runs = unsafe { get::<u32>(process, kAudioProcessPropertyIsRunningOutput) };
    runs.is_ok_and(|runs| runs != 0)
}

/// Every process that uses Core Audio.
pub(crate) fn audio_processes() -> Result<Vec<AudioProcess>, Failed> {
    let processes = objects(kAudioHardwarePropertyProcessObjectList)?.into_iter();
    let processes = processes.filter_map(|object| {
        // SAFETY: the types are those of the header. One that has just exited
        // has neither.
        unsafe {
            let pid = get::<libc::pid_t>(object, kAudioProcessPropertyPID).ok()?;
            Some(AudioProcess {
                object,
                pid: u32::try_from(pid).ok()?,
                sounds: has_output(object),
            })
        }
    });
    Ok(processes.collect())
}

/// Sets the rate of a device and waits until it runs at it.
pub(super) fn set_rate(device: AudioObjectID, wanted: f64) -> Result<(), CaptureError> {
    let rate = || unsafe { get::<f64>(device, kAudioDevicePropertyNominalSampleRate) };
    // SAFETY: a rate is an f64.
    unsafe { set(device, kAudioDevicePropertyNominalSampleRate, &wanted)? };
    // The device changes after the call has returned, and says so by its rate
    // alone. It took less than 50 ms on GitHub's Macs.
    let asked = Instant::now();
    while rate()? != wanted {
        if asked.elapsed() > Duration::from_secs(2) {
            return Err(CaptureError::UnsupportedFormat);
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    Ok(())
}

// ─── Notices ────────────────────────────────────────────────────────────────

/// What the system has told of since a cast last looked.
pub(super) struct Notices {
    processes: AtomicBool,
    output: AtomicBool,
    /// The cast's thread.
    thread: Thread,
}

/// Those that are listening. The system can still call a listener that was just
/// removed, so there is one for all, which stays.
static LISTENING: Mutex<Vec<Weak<Notices>>> = Mutex::new(Vec::new());

impl Notices {
    /// Wakes this thread at each change from now on, until dropped.
    pub fn listen() -> Result<Arc<Self>, Failed> {
        static IS_ADDED: Mutex<bool> = Mutex::new(false);
        // Not under the lock that the listener takes: Core Audio may hold one
        // of its own while it calls that.
        let mut is_added = IS_ADDED.lock().unwrap_or_else(PoisonError::into_inner);
        if !*is_added {
            for selector in [
                kAudioHardwarePropertyProcessObjectList,
                kAudioHardwarePropertyDefaultOutputDevice,
            ] {
                // SAFETY: the listener takes no data of ours.
                let status = unsafe {
                    AudioObjectAddPropertyListener(
                        SYSTEM,
                        NonNull::from(&mut address(selector)),
                        Some(told),
                        null_mut(),
                    )
                };
                ok("AudioObjectAddPropertyListener", status)?;
            }
            *is_added = true;
        }
        drop(is_added);
        let notices = Arc::new(Self {
            processes: AtomicBool::new(false),
            output: AtomicBool::new(false),
            thread: std::thread::current(),
        });
        let mut listening = LISTENING.lock().unwrap_or_else(PoisonError::into_inner);
        listening.retain(|notices| notices.strong_count() > 0);
        listening.push(Arc::downgrade(&notices));
        Ok(notices)
    }

    pub fn take(&self) -> Told {
        Told {
            processes: self.processes.swap(false, Ordering::AcqRel),
            output: self.output.swap(false, Ordering::AcqRel),
        }
    }
}

/// Called by a thread of Core Audio's that only tells of changes.
unsafe extern "C-unwind" fn told(
    _: AudioObjectID,
    count: u32,
    addresses: NonNull<AudioObjectPropertyAddress>,
    _: *mut c_void,
) -> i32 {
    // SAFETY: Core Audio gives this many addresses.
    let changed = unsafe { std::slice::from_raw_parts(addresses.as_ptr(), count as usize) };
    let listening = LISTENING.lock().unwrap_or_else(PoisonError::into_inner);
    for notices in listening.iter().filter_map(Weak::upgrade) {
        for address in changed {
            let is_output = address.mSelector == kAudioHardwarePropertyDefaultOutputDevice;
            let notice = if is_output {
                &notices.output
            } else {
                &notices.processes
            };
            notice.store(true, Ordering::Release);
        }
        notices.thread.unpark();
    }
    0
}

// ─── One tap ────────────────────────────────────────────────────────────────

/// A running tap in a private device of its own. Dropping it undoes its steps
/// in reverse.
pub(super) struct Tap {
    io: Option<Io>,
    device: AudioObjectID,
    tap: AudioObjectID,
    /// What has come through it.
    pub sound: Arc<Ring>,
    /// How long one block lasts.
    pub block: Duration,
}

impl Tap {
    /// Makes a tap on exactly `processes` and starts it. The sound wakes this
    /// thread.
    ///
    /// # Errors
    ///
    /// [`CaptureError::NotPermitted`] when the user has refused it, or has not
    /// answered within the 30 s that macOS waits.
    pub fn open(processes: &[AudioObjectID], muted: bool) -> Result<Self, CaptureError> {
        let mut tap = Self::create(processes, muted)?;
        // Right after the tap, and before anything else is made of it: this is
        // what asks the user.
        if let Err(failed) = tap.check() {
            if failed.is_unanswered() {
                // It is dead, and to destroy it takes as long again.
                std::thread::spawn(move || drop(tap));
            }
            return Err(failed.of_a_new_tap());
        }
        tap.add_device()?;
        tap.io = Some(Io::start(tap.device, Arc::clone(&tap.sound))?);
        Ok(tap)
    }

    fn create(processes: &[AudioObjectID], muted: bool) -> Result<Self, CaptureError> {
        let mut tap = Self {
            io: None,
            device: kAudioObjectUnknown,
            tap: kAudioObjectUnknown,
            sound: Arc::default(),
            block: Duration::ZERO,
        };
        // SAFETY: the function is of the header's type, the description lives
        // through the call, and the number is ours to write.
        let status = unsafe {
            let create: CreateTap = found(CREATE_TAP)
                .ok_or_else(|| CaptureError::Platform("this macOS has no taps".into()))?;
            let description = CATapDescription::initStereoMixdownOfProcesses(
                CATapDescription::alloc(),
                &numbers(processes),
            );
            description.setName(&NSString::from_str("Thaumic Cast"));
            description.setPrivate(true);
            description.setMuteBehavior(behavior(muted));
            create(Retained::as_ptr(&description), &mut tap.tap)
        };
        ok("AudioHardwareCreateProcessTap", status).map_err(Failed::of_a_new_tap)?;
        if tap.tap == kAudioObjectUnknown {
            // What it gives, after 30 s, while the question of an earlier tap
            // is still open.
            log::warn!("[Tap] macOS makes no tap. Its question may still be open");
            return Err(CaptureError::NotPermitted);
        }
        Ok(tap)
    }

    /// Whether we may hear other apps: writes the tap's description back as it
    /// is, which fails otherwise. Nothing else tells, a tap without the
    /// permission only gives silence.
    fn check(&self) -> Result<(), Failed> {
        self.change(|_| {})
    }

    /// Makes the device that holds the tap and nothing else. An output in it
    /// would tie the tap to that one.
    fn add_device(&mut self) -> Result<(), CaptureError> {
        // SAFETY: the type is that of the header.
        let format: AudioStreamBasicDescription =
            unsafe { get(self.tap, kAudioTapPropertyFormat)? };
        let flags =
            format.mFormatFlags & (kAudioFormatFlagIsFloat | kAudioFormatFlagIsNonInterleaved);
        if flags != kAudioFormatFlagIsFloat
            || format.mBitsPerChannel != 32
            || format.mChannelsPerFrame != u32::from(CHANNELS)
        {
            return Err(CaptureError::UnsupportedFormat);
        }

        let uid = text(self.tap, kAudioTapPropertyUID)?;
        let (yes, no) = (NSNumber::new_bool(true), NSNumber::new_bool(false));
        let taps = NSArray::from_retained_slice(&[dictionary(&[
            (kAudioSubTapUIDKey, &NSString::from_str(&uid)),
            (kAudioSubTapDriftCompensationKey, &yes),
        ])]);
        let description = dictionary(&[
            (
                kAudioAggregateDeviceNameKey,
                &NSString::from_str("Thaumic Cast"),
            ),
            (kAudioAggregateDeviceUIDKey, &NSUUID::new().UUIDString()),
            (kAudioAggregateDeviceTapListKey, &taps),
            // With it on, the start would wait until the app plays.
            (kAudioAggregateDeviceTapAutoStartKey, &no),
            (kAudioAggregateDeviceIsPrivateKey, &yes),
        ]);
        self.device = create_device(&description)?;
        // It converts from the rate of the output, whatever that is.
        set_rate(self.device, SAMPLE_RATE.into())?;
        // SAFETY: a number of frames is a u32.
        let frames: u32 = unsafe {
            // Only a wish: `Steady` takes blocks of any size.
            if let Err(e) = set(self.device, kAudioDevicePropertyBufferFrameSize, &BLOCK) {
                log::debug!("[Tap] The blocks keep their size: {e}");
            }
            get(self.device, kAudioDevicePropertyBufferFrameSize)?
        };
        self.block = Duration::from_secs(1) * frames / SAMPLE_RATE;
        log::info!(
            "[Tap] Opened: {} Hz, {frames} frames a block",
            format.mSampleRate
        );
        Ok(())
    }

    /// Whether the device has gone, as when Core Audio itself was restarted.
    pub fn is_dead(&self) -> bool {
        // SAFETY: the type is that of the header.
        let is_alive = unsafe { get::<u32>(self.device, kAudioDevicePropertyDeviceIsAlive) };
        !is_alive.is_ok_and(|is_alive| is_alive != 0)
    }

    pub fn set_processes(&self, processes: &[AudioObjectID]) -> Result<(), Failed> {
        // SAFETY: a plain setter.
        self.change(|description| unsafe { description.setProcesses(&numbers(processes)) })
    }

    pub fn set_muted(&self, muted: bool) -> Result<(), Failed> {
        // SAFETY: a plain setter.
        self.change(|description| unsafe { description.setMuteBehavior(behavior(muted)) })
    }

    /// Sets the mute to the other and back. Of all that was tried on macOS 26
    /// that alone brought the sound back each time, and mostly within 0.1 s.
    /// Rarely for macOS 15, see [`taps_stay_silent`].
    pub fn revive(&self) -> Result<(), Failed> {
        let unmuted = behavior(false);
        let mut before = unmuted;
        // SAFETY: a plain getter and setters.
        self.change(|description| unsafe {
            before = description.isMuted();
            description.setMuteBehavior(behavior(before == unmuted));
        })?;
        self.change(|description| unsafe { description.setMuteBehavior(before) })
    }

    /// Reads the description of the running tap, changes it and writes it back.
    fn change(&self, change: impl FnOnce(&CATapDescription)) -> Result<(), Failed> {
        // SAFETY: the property is a CATapDescription, read as one that is ours
        // to release, and written as a pointer to one that lives through the
        // call.
        unsafe {
            let description = get::<*mut CATapDescription>(self.tap, kAudioTapPropertyDescription)?;
            let description = Retained::from_raw(description).ok_or(Failed {
                call: "the tap, which has no description,",
                status: 0,
            })?;
            // Then its list would name those it does not hear, and an empty
            // one mean every app there is.
            if description.isExclusive() {
                return Err(Failed {
                    call: "the tap, which is exclusive,",
                    status: 0,
                });
            }
            change(&description);
            let description = Retained::as_ptr(&description);
            set(self.tap, kAudioTapPropertyDescription, &description)
        }
    }
}

impl Drop for Tap {
    fn drop(&mut self) {
        self.io = None;
        // SAFETY: both are ours, and nothing uses them after this.
        unsafe {
            if self.device != kAudioObjectUnknown {
                AudioHardwareDestroyAggregateDevice(self.device);
            }
            if self.tap != kAudioObjectUnknown {
                if let Some(destroy) = found::<DestroyTap>(DESTROY_TAP) {
                    destroy(self.tap);
                }
            }
        }
    }
}

/// Makes a device out of others, as `description` says.
pub(super) fn create_device(
    description: &NSDictionary<NSString, AnyObject>,
) -> Result<AudioObjectID, Failed> {
    let mut device = kAudioObjectUnknown;
    // SAFETY: an NSDictionary is a CFDictionary, and lives through the call.
    let status = unsafe {
        let description = &*std::ptr::from_ref(description).cast::<CFDictionary>();
        AudioHardwareCreateAggregateDevice(description, NonNull::from(&mut device))
    };
    ok("AudioHardwareCreateAggregateDevice", status)?;
    Ok(device)
}

/// The app is silent on this Mac only while the tap is read, so not after we
/// are gone.
fn behavior(muted: bool) -> CATapMuteBehavior {
    if muted {
        CATapMuteBehavior::MutedWhenTapped
    } else {
        CATapMuteBehavior::Unmuted
    }
}

fn numbers(processes: &[AudioObjectID]) -> Retained<NSArray<NSNumber>> {
    let numbers: Vec<_> = processes.iter().map(|id| NSNumber::new_u32(*id)).collect();
    NSArray::from_retained_slice(&numbers)
}

pub(super) fn dictionary(
    entries: &[(&CStr, &AnyObject)],
) -> Retained<NSDictionary<NSString, AnyObject>> {
    let key = |(key, _): &(&CStr, _)| NSString::from_str(&key.to_string_lossy());
    let keys: Vec<_> = entries.iter().map(key).collect();
    let keys: Vec<&NSString> = keys.iter().map(|key| &**key).collect();
    let values: Vec<_> = entries.iter().map(|(_, value)| *value).collect();
    NSDictionary::from_slices(&keys, &values)
}

// ─── The callback ───────────────────────────────────────────────────────────

/// A device that is running, and hands its input to a [`Ring`]. Dropping it
/// stops the device, and only then frees what the callback uses.
pub(super) struct Io {
    device: AudioObjectID,
    callback: AudioDeviceIOProcID,
    _input: Box<Input>,
}

/// What the callback uses.
struct Input {
    sound: Arc<Ring>,
    /// The thread that reads it.
    thread: Thread,
}

/// The device started last, and its callback. For the live test that stops it
/// behind a cast's back.
#[cfg(test)]
pub(super) static STARTED: Mutex<Option<(AudioObjectID, AudioDeviceIOProcID)>> = Mutex::new(None);

impl Io {
    /// Starts `device`. Its sound wakes this thread.
    pub fn start(device: AudioObjectID, sound: Arc<Ring>) -> Result<Self, Failed> {
        let input = Box::new(Input {
            sound,
            thread: std::thread::current(),
        });
        let mut callback = None;
        let data = std::ptr::from_ref(&*input).cast_mut().cast();
        // SAFETY: the box outlives the callback, see `drop`.
        unsafe {
            let made = NonNull::from(&mut callback);
            let status = AudioDeviceCreateIOProcID(device, Some(heard), data, made);
            ok("AudioDeviceCreateIOProcID", status)?;
        }
        let io = Self {
            device,
            callback,
            _input: input,
        };
        // SAFETY: the callback was just added.
        ok("AudioDeviceStart", unsafe {
            AudioDeviceStart(device, callback)
        })?;
        #[cfg(test)]
        {
            *STARTED.lock().unwrap() = Some((device, callback));
        }
        Ok(io)
    }
}

impl Drop for Io {
    fn drop(&mut self) {
        // SAFETY: the callback is ours. The stop waits for one that runs.
        unsafe {
            AudioDeviceStop(self.device, self.callback);
            AudioDeviceDestroyIOProcID(self.device, self.callback);
        }
    }
}

/// Called by Core Audio's sound thread for each block. It must not wait, so it
/// neither locks nor allocates: [`Ring::write`] does not, reading the clock
/// does not, and waking a thread is one signal to a semaphore.
unsafe extern "C-unwind" fn heard(
    _: AudioObjectID,
    _: NonNull<AudioTimeStamp>,
    input: NonNull<AudioBufferList>,
    time: NonNull<AudioTimeStamp>,
    _: NonNull<AudioBufferList>,
    _: NonNull<AudioTimeStamp>,
    data: *mut c_void,
) -> i32 {
    // SAFETY: the data is the box of `Io::start`, the buffers and the time are
    // Core Audio's for the length of this call, and the size is the buffer's.
    let (reader, samples, time) = unsafe {
        let (list, time) = (input.as_ref(), time.as_ref());
        let buffer = list.mBuffers[0];
        if list.mNumberBuffers == 0
            || buffer.mNumberChannels != u32::from(CHANNELS)
            || buffer.mData.is_null()
        {
            return 0;
        }
        let length = buffer.mDataByteSize as usize / size_of::<f32>();
        let samples = std::slice::from_raw_parts(buffer.mData.cast::<f32>(), length);
        (&*data.cast::<Input>(), samples, time)
    };
    let is_valid = time.mFlags.contains(AudioTimeStampFlags::SampleTimeValid);
    let position = (is_valid && time.mSampleTime >= 0.0).then_some(time.mSampleTime as u64);
    reader.sound.write(samples, position, Instant::now());
    reader.thread.unpark();
    0
}
