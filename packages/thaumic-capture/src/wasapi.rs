//! WASAPI process-specific loopback capture source.
//!
//! Captures audio from a specific process via WASAPI loopback on Windows.
//! Requires Windows build 20348 or later: Windows 11 or Windows Server 2022.
//! Microsoft's docs call it "Windows 10 Build 20348", but no Windows 10 release
//! reaches that build (the last is 19045).

use std::mem::ManuallyDrop;
use std::pin::Pin;
use std::ptr;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use thaumic_core::capture::{AudioSink, AudioSource, BufferFlags, CaptureError, CaptureHandle};
use thaumic_core::stream::AudioFormat;
use tokio_util::sync::CancellationToken;
use windows::core::{implement, IUnknown, Interface, Owned, HRESULT, PCWSTR};
use windows::Win32::Foundation::{HANDLE, WAIT_OBJECT_0};
use windows::Win32::Media::Audio::{
    ActivateAudioInterfaceAsync, IActivateAudioInterfaceAsyncOperation,
    IActivateAudioInterfaceCompletionHandler, IActivateAudioInterfaceCompletionHandler_Impl,
    IAudioCaptureClient, IAudioClient, AUDCLNT_BUFFERFLAGS_DATA_DISCONTINUITY,
    AUDCLNT_BUFFERFLAGS_SILENT, AUDCLNT_E_ALREADY_INITIALIZED, AUDCLNT_E_BUFFER_ERROR,
    AUDCLNT_E_DEVICE_INVALIDATED, AUDCLNT_SHAREMODE_SHARED, AUDCLNT_STREAMFLAGS_EVENTCALLBACK,
    AUDCLNT_STREAMFLAGS_LOOPBACK, AUDIOCLIENT_ACTIVATION_PARAMS, AUDIOCLIENT_ACTIVATION_PARAMS_0,
    AUDIOCLIENT_ACTIVATION_TYPE_PROCESS_LOOPBACK, AUDIOCLIENT_PROCESS_LOOPBACK_PARAMS,
    PROCESS_LOOPBACK_MODE_INCLUDE_TARGET_PROCESS_TREE, VIRTUAL_AUDIO_DEVICE_PROCESS_LOOPBACK,
    WAVEFORMATEX,
};
use windows::Win32::System::Com::StructuredStorage::{
    PROPVARIANT, PROPVARIANT_0, PROPVARIANT_0_0, PROPVARIANT_0_0_0,
};
use windows::Win32::System::Com::{BLOB, COINIT_MULTITHREADED};
use windows::Win32::System::Threading::{
    AvRevertMmThreadCharacteristics, AvSetMmThreadCharacteristicsW, AvSetMmThreadPriority,
    CreateEventW, SetEvent, WaitForSingleObject, AVRT_PRIORITY_HIGH,
};
use windows::Win32::System::Variant::VT_BLOB;
use windows_core::AsImpl;

use std::sync::Mutex;

use crate::process::{Com, Process};

const WAVE_FORMAT_IEEE_FLOAT: u16 = 0x0003;
const WAVE_FORMAT_PCM: u16 = 0x0001;

// ─── COM Completion Handler ─────────────────────────────────────────────────

/// The event the completion handler signals when activation finishes.
struct ActivationEvent(Owned<HANDLE>);

// SAFETY: an event handle is a kernel object reference that any thread may
// signal or wait on; the handler only passes it to SetEvent.
unsafe impl Send for ActivationEvent {}
unsafe impl Sync for ActivationEvent {}

/// The activation result, handed from the completion callback to the
/// capture thread.
struct ActivationResult(Option<windows::core::Result<IAudioClient>>);

// SAFETY: the capture thread joins the MTA before activating, and Windows
// calls ActivateCompleted on an MTA worker thread, so the IAudioClient only
// moves between threads of the same apartment, which COM allows without
// marshalling. It is only reached through the handler's Mutex.
unsafe impl Send for ActivationResult {}

// windows 0.101 requires #[implement] objects to be Send + Sync.
#[implement(IActivateAudioInterfaceCompletionHandler)]
struct CompletionHandler {
    event: ActivationEvent,
    result: Mutex<ActivationResult>,
}

impl IActivateAudioInterfaceCompletionHandler_Impl for CompletionHandler_Impl {
    fn ActivateCompleted(
        &self,
        activate_operation: windows_core::Ref<IActivateAudioInterfaceAsyncOperation>,
    ) -> windows::core::Result<()> {
        let client_result = (|| -> windows::core::Result<IAudioClient> {
            let mut hr = HRESULT(0);
            let mut activated: Option<IUnknown> = None;

            unsafe {
                activate_operation
                    .as_ref()
                    .ok_or_else(|| windows::core::Error::from(HRESULT(-1)))?
                    .GetActivateResult(&mut hr, &mut activated)?
            };
            hr.ok()?;

            match activated {
                Some(unk) => unk.cast::<IAudioClient>(),
                None => Err(windows::core::Error::from(HRESULT(-1))),
            }
        })();

        // Recover from mutex poisoning rather than panicking across COM boundary
        self.result.lock().unwrap_or_else(|e| e.into_inner()).0 = Some(client_result);
        let _ = unsafe { SetEvent(*self.event.0) };
        Ok(())
    }
}

// ─── WasapiSource ───────────────────────────────────────────────────────────

/// Single-use WASAPI process loopback capture source.
///
/// Create a new instance for each capture session.
pub struct WasapiSource {
    process: Arc<Process>,
    buffer_ms: u32,
    started: AtomicBool,
    /// Format negotiated with the audio engine, set by `start()` once the
    /// capture thread has initialized its client.
    negotiated: Mutex<Option<AudioFormat>>,
}

/// Capture buffer requested from the audio engine, in milliseconds.
///
/// The engine still signals the capture thread every period (10 ms) and the
/// thread drains everything available each time, so this adds no latency.
/// What it buys is tolerance: the buffer is how late the capture thread may
/// wake before the engine has nowhere to put the next period. Requested at
/// one period, as it used to be, any wake-up more than 10 ms late lost audio,
/// and on a two-core tablet under load that happened many times a minute,
/// with the loss arriving as silence rather than a flagged discontinuity.
const DEFAULT_BUFFER_MS: u32 = 200;

impl WasapiSource {
    /// Creates a source that captures the process `pid` and its children. It
    /// keeps that process open, so the id cannot become another's.
    ///
    /// # Errors
    ///
    /// [`CaptureError::AppGone`] when no process has that id, and
    /// [`CaptureError::AccessDenied`] when Windows refuses it, as it does for
    /// a program that runs as administrator.
    pub fn open(pid: u32) -> Result<Self, CaptureError> {
        Ok(Self::of(Arc::new(Process::pin(pid)?)))
    }

    /// Creates a source that captures `process`, which was pinned.
    pub(crate) fn of(process: Arc<Process>) -> Self {
        Self {
            process,
            buffer_ms: DEFAULT_BUFFER_MS,
            started: AtomicBool::new(false),
            negotiated: Mutex::new(None),
        }
    }

    /// Set the WASAPI buffer size in milliseconds (see [`DEFAULT_BUFFER_MS`]).
    pub fn with_buffer_ms(mut self, ms: u32) -> Self {
        self.buffer_ms = ms;
        self
    }
}

impl AudioSource for WasapiSource {
    fn start(&self, sink: Arc<dyn AudioSink>) -> Result<CaptureHandle, CaptureError> {
        if self.started.swap(true, Ordering::SeqCst) {
            return Err(CaptureError::AlreadyStarted);
        }

        let (error_tx, mut error_rx) = tokio::sync::mpsc::channel(8);
        let (format_tx, format_rx) = std::sync::mpsc::channel::<AudioFormat>();
        let cancel = CancellationToken::new();
        let cancel_clone = cancel.clone();
        let process = Arc::clone(&self.process);
        let buffer_ms = self.buffer_ms;

        let join_handle = std::thread::Builder::new()
            .name("wasapi-capture".to_string())
            .spawn(move || {
                let captured = capture(&process, buffer_ms, sink, &cancel_clone, format_tx);
                if let Err(e) = captured {
                    log::error!("Capture thread error: {}", e);
                    let _ = error_tx.try_send(e);
                }
            })
            .map_err(|e| CaptureError::ThreadSpawn(e.to_string()))?;

        // Wait for the capture thread to negotiate a format with the audio
        // engine so `format()` reports what will actually be delivered. Every
        // exit path of the thread drops the sender, and activation waits are
        // bounded, so this cannot block indefinitely.
        match format_rx.recv() {
            Ok(format) => {
                *self.negotiated.lock().unwrap_or_else(|e| e.into_inner()) = Some(format);
            }
            Err(_) => {
                // The thread exited before initializing; surface its error.
                cancel.cancel();
                let _ = join_handle.join();
                return Err(error_rx.try_recv().unwrap_or_else(|_| {
                    CaptureError::Platform(
                        "Capture thread exited before negotiating a format".into(),
                    )
                }));
            }
        }

        Ok(CaptureHandle::new(error_rx, cancel, join_handle))
    }

    fn name(&self) -> &str {
        "WASAPI Process Loopback"
    }

    /// The negotiated format once `start()` has returned; the preferred
    /// format (48 kHz stereo Float32) before that.
    fn format(&self) -> AudioFormat {
        self.negotiated
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .unwrap_or(AudioFormat {
                sample_rate: 48000,
                channels: 2,
                bits_per_sample: 32,
            })
    }
}

// ─── Capture Thread ─────────────────────────────────────────────────────────

fn capture(
    process: &Process,
    buffer_ms: u32,
    sink: Arc<dyn AudioSink>,
    cancel: &CancellationToken,
    format_tx: std::sync::mpsc::Sender<AudioFormat>,
) -> Result<(), CaptureError> {
    let pid = process.pid;

    // 1. COM init. Everything below is released before it ends.
    let _com = Com::join(COINIT_MULTITHREADED)
        .map_err(|e| CaptureError::Platform(format!("COM init failed: {}", e)))?;

    // 2. Activate process loopback
    let audio_client = activate_process_loopback(pid)
        .map_err(|e| CaptureError::Platform(format!("Loopback activation failed: {}", e)))?;

    // 3. Initialize with format/flag trial
    let buffer_duration = (buffer_ms as i64) * 10_000; // 100ns units
    let (audio_client, use_event, channels, sample_rate, bits_per_sample) =
        initialize_audio_client(audio_client, buffer_duration, pid)?;

    log::info!(
        "WASAPI capture initialized: {}Hz, {}ch, {}bit, buffer={}ms, event={}",
        sample_rate,
        channels,
        bits_per_sample,
        buffer_ms,
        use_event
    );

    // Report the negotiated format to `start()`, which blocks on it.
    let _ = format_tx.send(AudioFormat {
        sample_rate,
        channels,
        bits_per_sample,
    });

    // Create capture event if using event-driven mode
    let capture_event = if use_event {
        let evt = unsafe {
            CreateEventW(None, false, false, None)
                .map(|event| Owned::new(event))
                .map_err(|e| CaptureError::Platform(format!("CreateEvent failed: {}", e)))?
        };
        unsafe {
            audio_client
                .SetEventHandle(*evt)
                .map_err(|e| CaptureError::Platform(format!("SetEventHandle failed: {}", e)))?;
        }
        Some(evt)
    } else {
        None
    };

    let capture_client: IAudioCaptureClient = unsafe {
        audio_client
            .GetService()
            .map_err(|e| CaptureError::Platform(format!("GetService failed: {}", e)))?
    };

    // 4. MMCSS elevation
    // Note: MMCSS code is duplicated from streaming_runtime.rs because that module uses
    // windows-sys 0.61, while this crate uses windows 0.62. The types are incompatible
    // and cannot be shared. Both implementations are small (~30 lines) and stable.
    let _mmcss = elevate_thread_mmcss();

    // 5. Start capture
    unsafe {
        audio_client
            .Start()
            .map_err(|e| CaptureError::Platform(format!("IAudioClient::Start failed: {}", e)))?;
    }
    let _started = Started(audio_client);

    log::info!("WASAPI capture started for PID {}", pid);

    // 6. Capture loop
    let poll_interval = std::time::Duration::from_millis((buffer_ms / 2).max(1) as u64);
    let mut total_frames: u64 = 0;
    let mut silent_frames: u64 = 0;
    let mut empty_callbacks: u64 = 0;
    let mut stats_timer = std::time::Instant::now();
    // Stream-relative index the next packet should start at; a packet that
    // starts later means the engine discarded audio in between. The jump is
    // bounded by wall-clock time since capture start (the device position
    // cannot run ahead of the clock by more than the engine buffer), so a
    // position re-base that is not a real loss cannot inject a jitter buffer
    // of silence, while a real loss after a burst of stale packets still
    // reports in full.
    let mut expected_pos: Option<u64> = None;
    let capture_started = std::time::Instant::now();
    let clock_slack_frames = sample_rate as u64 / 10 + frames_per_buffer(buffer_ms, sample_rate);
    // Frames from packets this loop had to skip (unreadable buffers), owed
    // to the sink as loss on the next packet.
    let mut pending_lost: u64 = 0;
    // Discontinuity reporting, rate limited to one line per second.
    let mut disc_events: u64 = 0;
    let mut disc_frames: u64 = 0;
    let mut disc_log_at = std::time::Instant::now();

    while !cancel.is_cancelled() {
        // WASAPI keeps returning empty buffers after the process exits, so it
        // is asked itself.
        if process.has_exited() {
            log::info!("Target process {} exited, stopping capture", pid);
            return Err(CaptureError::ProcessExited);
        }

        if let Some(evt) = &capture_event {
            // Looked at after a wait in vain too: a stopped audio service
            // signals nothing more, and only GetBuffer tells of it.
            unsafe { WaitForSingleObject(**evt, 200) };
        } else {
            std::thread::sleep(poll_interval);
        }

        // Drain all available packets
        let mut got_data = false;
        loop {
            let mut buffer: *mut u8 = ptr::null_mut();
            let mut frames_available: u32 = 0;
            let mut flags: u32 = 0;
            let mut device_pos: u64 = 0;

            let hr = unsafe {
                capture_client.GetBuffer(
                    &mut buffer,
                    &mut frames_available,
                    &mut flags,
                    Some(&mut device_pos as *mut u64),
                    None,
                )
            };

            if let Err(e) = hr {
                if let Some(ended) = read_error(&e) {
                    log::warn!("The capture of PID {} ended: {}", pid, e);
                    return Err(ended);
                }
                break;
            }

            if frames_available == 0 {
                break;
            }

            got_data = true;
            total_frames += frames_available as u64;

            // Frames lost between packets, from the device position. The
            // discontinuity flag alone says nothing about how much was lost.
            let now = std::time::Instant::now();
            let lost_frames = match expected_pos {
                None => 0,
                Some(expected) => {
                    let pos_delta = device_pos.saturating_sub(expected);
                    let clock_frames = (now.duration_since(capture_started).as_secs_f64()
                        * sample_rate as f64) as u64;
                    let max_by_clock = (clock_frames + clock_slack_frames).saturating_sub(expected);
                    (pos_delta.min(max_by_clock) + pending_lost).min(u32::MAX as u64) as u32
                }
            };
            pending_lost = 0;
            expected_pos = Some(device_pos + frames_available as u64);

            let buf_flags = BufferFlags {
                discontinuity: flags & AUDCLNT_BUFFERFLAGS_DATA_DISCONTINUITY.0 as u32 != 0
                    || lost_frames > 0,
                silent: flags & AUDCLNT_BUFFERFLAGS_SILENT.0 as u32 != 0,
                lost_frames,
            };

            if buf_flags.discontinuity {
                disc_events += 1;
                disc_frames += lost_frames as u64;
                // First event of a burst logs at once; the rest aggregate for
                // a second and are flushed with the periodic stats below.
                if disc_events == 1
                    || now.duration_since(disc_log_at) >= std::time::Duration::from_secs(1)
                {
                    log::warn!(
                        "WASAPI discontinuity: {} event(s), {} frames lost",
                        disc_events,
                        disc_frames
                    );
                    disc_events = 0;
                    disc_frames = 0;
                    disc_log_at = now;
                }
            }

            if buf_flags.silent {
                silent_frames += frames_available as u64;
            }

            let sample_count = frames_available as usize * channels as usize;
            if !buffer.is_null() && sample_count > 0 {
                if bits_per_sample == 32 {
                    // Float32 path (most common)
                    // WASAPI shared-mode buffers should always be f32-aligned,
                    // but skip gracefully rather than panicking the capture thread.
                    if !buffer.cast::<f32>().is_aligned() {
                        log::error!("WASAPI buffer misaligned, skipping frame");
                        // Owed to the sink as loss on the next packet.
                        pending_lost += frames_available as u64 + lost_frames as u64;
                        unsafe {
                            let _ = capture_client.ReleaseBuffer(frames_available);
                        }
                        continue;
                    }
                    let src =
                        unsafe { std::slice::from_raw_parts(buffer as *const f32, sample_count) };
                    sink.push_audio(src, frames_available, channels, buf_flags);
                } else {
                    // PCM16 fallback — convert i16 to f32 before pushing to sink
                    let src =
                        unsafe { std::slice::from_raw_parts(buffer as *const i16, sample_count) };
                    let float_samples: Vec<f32> = src.iter().map(|&s| s as f32 / 32768.0).collect();
                    sink.push_audio(&float_samples, frames_available, channels, buf_flags);
                }
            } else {
                // Unreadable packet: owed to the sink as loss on the next one.
                pending_lost += frames_available as u64 + lost_frames as u64;
            }

            unsafe {
                let _ = capture_client.ReleaseBuffer(frames_available);
            }
        }

        if !got_data {
            empty_callbacks += 1;
        }

        // Log stats every 5 seconds
        if stats_timer.elapsed() >= std::time::Duration::from_secs(5) {
            if disc_events > 0 {
                log::warn!(
                    "WASAPI discontinuity: {} event(s), {} frames lost",
                    disc_events,
                    disc_frames
                );
                disc_events = 0;
                disc_frames = 0;
                disc_log_at = std::time::Instant::now();
            }
            let silent_pct = if total_frames > 0 {
                (silent_frames as f64 / total_frames as f64) * 100.0
            } else {
                0.0
            };
            log::info!(
                "WASAPI stats (PID {}): total={}f, silent={}f ({:.1}%), empty_callbacks={}",
                pid,
                total_frames,
                silent_frames,
                silent_pct,
                empty_callbacks
            );
            total_frames = 0;
            silent_frames = 0;
            empty_callbacks = 0;
            stats_timer = std::time::Instant::now();
        }
    }

    log::info!("WASAPI capture stopped for PID {}", pid);
    Ok(())
}

/// A running audio client, stopped when it is dropped.
struct Started(IAudioClient);

impl Drop for Started {
    fn drop(&mut self) {
        let _ = unsafe { self.0.Stop() };
    }
}

/// What a failed `GetBuffer` means. `None` is to try again on the next pass.
/// "No audio yet" is not an error but a success code.
fn read_error(error: &windows::core::Error) -> Option<CaptureError> {
    match error.code() {
        AUDCLNT_E_BUFFER_ERROR => None,
        AUDCLNT_E_DEVICE_INVALIDATED => Some(CaptureError::DeviceDisconnected),
        _ => Some(CaptureError::Platform(format!("GetBuffer failed: {error}"))),
    }
}

// ─── Audio Client Initialization ────────────────────────────────────────────

/// Try multiple format + flag combinations.
/// Returns (initialized_client, use_event, channels, sample_rate).
///
/// On `AUDCLNT_E_ALREADY_INITIALIZED`, re-activates a fresh `IAudioClient` and retries.
fn initialize_audio_client(
    client: IAudioClient,
    buffer_duration: i64,
    pid: u32,
) -> Result<(IAudioClient, bool, u16, u32, u16), CaptureError> {
    let fmt_float32_48k = make_waveformat(WAVE_FORMAT_IEEE_FLOAT, 2, 48000, 32);
    let fmt_float32_44k = make_waveformat(WAVE_FORMAT_IEEE_FLOAT, 2, 44100, 32);
    let fmt_pcm16_48k = make_waveformat(WAVE_FORMAT_PCM, 2, 48000, 16);
    let fmt_pcm16_44k = make_waveformat(WAVE_FORMAT_PCM, 2, 44100, 16);

    let flag_combos: &[(u32, &str)] = &[
        (
            AUDCLNT_STREAMFLAGS_LOOPBACK | AUDCLNT_STREAMFLAGS_EVENTCALLBACK,
            "LOOPBACK|EVENTCALLBACK",
        ),
        (AUDCLNT_STREAMFLAGS_LOOPBACK, "LOOPBACK"),
        (AUDCLNT_STREAMFLAGS_EVENTCALLBACK, "EVENTCALLBACK"),
        (0, "none"),
    ];

    let formats: &[(&WAVEFORMATEX, u16, u32, u16)] = &[
        (&fmt_float32_48k, 2, 48000, 32),
        (&fmt_float32_44k, 2, 44100, 32),
        (&fmt_pcm16_48k, 2, 48000, 16),
        (&fmt_pcm16_44k, 2, 44100, 16),
    ];

    let mut current_client = client;
    let mut need_reactivate = false;

    for &(fmt, channels, sample_rate, bits) in formats {
        for &(flags, flag_desc) in flag_combos {
            if need_reactivate {
                current_client = activate_process_loopback(pid)
                    .map_err(|e| CaptureError::Platform(format!("Re-activation failed: {}", e)))?;
                need_reactivate = false;
            }

            let hr = unsafe {
                current_client.Initialize(
                    AUDCLNT_SHAREMODE_SHARED,
                    flags,
                    buffer_duration,
                    0,
                    fmt,
                    None,
                )
            };

            match hr {
                Ok(()) => {
                    let use_event = (flags & AUDCLNT_STREAMFLAGS_EVENTCALLBACK) != 0;
                    log::info!("WASAPI initialized: {}bit, flags={}", bits, flag_desc);
                    return Ok((current_client, use_event, channels, sample_rate, bits));
                }
                Err(e) => {
                    log::debug!("Initialize failed: flags={} → {}", flag_desc, e);
                    if e.code() == AUDCLNT_E_ALREADY_INITIALIZED {
                        // Client is permanently dead, need fresh one
                        need_reactivate = true;
                    }
                }
            }
        }
    }

    Err(CaptureError::UnsupportedFormat)
}

// ─── Process Loopback Activation ────────────────────────────────────────────

fn activate_process_loopback(pid: u32) -> windows::core::Result<IAudioClient> {
    log::info!("Activating process loopback for PID {}", pid);
    unsafe {
        let event = Owned::new(CreateEventW(None, false, false, None)?);

        let handler: IActivateAudioInterfaceCompletionHandler = CompletionHandler {
            event: ActivationEvent(event),
            result: Mutex::new(ActivationResult(None)),
        }
        .into();

        let mut params = AUDIOCLIENT_ACTIVATION_PARAMS {
            ActivationType: AUDIOCLIENT_ACTIVATION_TYPE_PROCESS_LOOPBACK,
            Anonymous: AUDIOCLIENT_ACTIVATION_PARAMS_0 {
                ProcessLoopbackParams: AUDIOCLIENT_PROCESS_LOOPBACK_PARAMS {
                    TargetProcessId: pid,
                    ProcessLoopbackMode: PROCESS_LOOPBACK_MODE_INCLUDE_TARGET_PROCESS_TREE,
                },
            },
        };

        let pinned_params = Pin::new(&mut params);

        let prop = PROPVARIANT {
            Anonymous: PROPVARIANT_0 {
                Anonymous: ManuallyDrop::new(PROPVARIANT_0_0 {
                    vt: VT_BLOB,
                    wReserved1: 0,
                    wReserved2: 0,
                    wReserved3: 0,
                    Anonymous: PROPVARIANT_0_0_0 {
                        blob: BLOB {
                            cbSize: std::mem::size_of::<AUDIOCLIENT_ACTIVATION_PARAMS>() as u32,
                            pBlobData: &*pinned_params as *const _ as *mut u8,
                        },
                    },
                }),
            },
        };

        let activation_prop = ManuallyDrop::new(prop);

        let _async_op: IActivateAudioInterfaceAsyncOperation = ActivateAudioInterfaceAsync(
            VIRTUAL_AUDIO_DEVICE_PROCESS_LOOPBACK,
            &IAudioClient::IID,
            Some(&*activation_prop),
            &handler,
        )?;

        // Wait for completion (up to 5 seconds). The handler owns the event, so
        // one that fires after that still signals its own.
        let inner: &CompletionHandler = handler.as_impl();
        if WaitForSingleObject(*inner.event.0, 5000) != WAIT_OBJECT_0 {
            return Err(windows::core::Error::from(HRESULT(-1)));
        }

        let guard = inner.result.lock().unwrap_or_else(|e| e.into_inner());
        match guard.0.as_ref() {
            Some(Ok(client)) => Ok(client.clone()),
            Some(Err(e)) => Err(e.clone()),
            None => Err(windows::core::Error::from(HRESULT(-1))),
        }
    }
}

// ─── MMCSS ──────────────────────────────────────────────────────────────────

/// This thread's MMCSS registration, reverted when it is dropped.
struct Mmcss(HANDLE);

impl Drop for Mmcss {
    fn drop(&mut self) {
        let _ = unsafe { AvRevertMmThreadCharacteristics(self.0) };
    }
}

fn elevate_thread_mmcss() -> Option<Mmcss> {
    // Mirrors thaumic_core's priority switch (this crate cannot depend on it):
    // with THAUMIC_NO_PRIORITY_BOOST set, the capture thread keeps the
    // default scheduling so it cannot starve the browser it is capturing.
    if std::env::var_os("THAUMIC_NO_PRIORITY_BOOST").is_some_and(|v| !v.is_empty() && v != "0") {
        log::info!("MMCSS: not registering the capture thread (THAUMIC_NO_PRIORITY_BOOST is set)");
        return None;
    }

    let task_name_wide: Vec<u16> = "Pro Audio\0".encode_utf16().collect();
    let mut task_index: u32 = 0;

    let handle =
        unsafe { AvSetMmThreadCharacteristicsW(PCWSTR(task_name_wide.as_ptr()), &mut task_index) };

    match handle {
        Ok(h) => {
            if !h.is_invalid() {
                log::info!("MMCSS: registered 'Pro Audio' (task index: {})", task_index);
                let _ = unsafe { AvSetMmThreadPriority(h, AVRT_PRIORITY_HIGH) };
                Some(Mmcss(h))
            } else {
                log::warn!("MMCSS: failed to register");
                None
            }
        }
        Err(e) => {
            log::warn!("MMCSS: unavailable ({})", e);
            None
        }
    }
}

// ─── Helpers ────────────────────────────────────────────────────────────────

/// Frames held by an engine buffer of `buffer_ms` at `sample_rate`.
fn frames_per_buffer(buffer_ms: u32, sample_rate: u32) -> u64 {
    buffer_ms as u64 * sample_rate as u64 / 1000
}

fn make_waveformat(tag: u16, channels: u16, sample_rate: u32, bits: u16) -> WAVEFORMATEX {
    let block_align = channels * (bits / 8);
    WAVEFORMATEX {
        wFormatTag: tag,
        nChannels: channels,
        nSamplesPerSec: sample_rate,
        nAvgBytesPerSec: sample_rate * block_align as u32,
        nBlockAlign: block_align,
        wBitsPerSample: bits,
        cbSize: 0,
    }
}

#[cfg(test)]
mod tests {
    use windows::Win32::Media::Audio::AUDCLNT_E_SERVICE_NOT_RUNNING;

    use super::*;

    #[test]
    fn only_a_busy_buffer_is_tried_again() {
        let read = |code| read_error(&windows::core::Error::from(code));
        assert!(read(AUDCLNT_E_BUFFER_ERROR).is_none());
        assert!(matches!(
            read(AUDCLNT_E_DEVICE_INVALIDATED),
            Some(CaptureError::DeviceDisconnected)
        ));
        assert!(matches!(
            read(AUDCLNT_E_SERVICE_NOT_RUNNING),
            Some(CaptureError::Platform(_))
        ));
    }

    #[test]
    fn a_process_that_has_gone_is_refused_before_anything_starts() {
        assert!(matches!(
            WasapiSource::open(3_999_999_999),
            Err(CaptureError::AppGone)
        ));
    }
}
