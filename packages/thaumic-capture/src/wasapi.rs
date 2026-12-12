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
use windows::core::{implement, IUnknown, Interface, HRESULT, PCWSTR};
use windows::Win32::Foundation::{CloseHandle, HANDLE, WAIT_OBJECT_0};
use windows::Win32::Media::Audio::{
    ActivateAudioInterfaceAsync, IActivateAudioInterfaceAsyncOperation,
    IActivateAudioInterfaceCompletionHandler, IActivateAudioInterfaceCompletionHandler_Impl,
    IAudioCaptureClient, IAudioClient, AUDCLNT_BUFFERFLAGS_DATA_DISCONTINUITY,
    AUDCLNT_BUFFERFLAGS_SILENT, AUDCLNT_SHAREMODE_SHARED, AUDCLNT_STREAMFLAGS_EVENTCALLBACK,
    AUDCLNT_STREAMFLAGS_LOOPBACK, AUDIOCLIENT_ACTIVATION_PARAMS, AUDIOCLIENT_ACTIVATION_PARAMS_0,
    AUDIOCLIENT_ACTIVATION_TYPE_PROCESS_LOOPBACK, AUDIOCLIENT_PROCESS_LOOPBACK_PARAMS,
    PROCESS_LOOPBACK_MODE_INCLUDE_TARGET_PROCESS_TREE, VIRTUAL_AUDIO_DEVICE_PROCESS_LOOPBACK,
    WAVEFORMATEX,
};
use windows::Win32::System::Com::StructuredStorage::{
    PROPVARIANT, PROPVARIANT_0, PROPVARIANT_0_0, PROPVARIANT_0_0_0,
};
use windows::Win32::System::Com::{CoInitializeEx, CoUninitialize, BLOB, COINIT_MULTITHREADED};
use windows::Win32::System::Threading::{
    AvRevertMmThreadCharacteristics, AvSetMmThreadCharacteristicsW, AvSetMmThreadPriority,
    CreateEventW, OpenProcess, SetEvent, WaitForSingleObject, AVRT_PRIORITY_HIGH,
    PROCESS_SYNCHRONIZE,
};
use windows::Win32::System::Variant::VT_BLOB;
use windows_core::AsImpl;

use std::sync::Mutex;

const WAVE_FORMAT_IEEE_FLOAT: u16 = 0x0003;
const WAVE_FORMAT_PCM: u16 = 0x0001;

/// AUDCLNT_E_ALREADY_INITIALIZED
const E_ALREADY_INITIALIZED: u32 = 0x88890002;
/// AUDCLNT_E_DEVICE_INVALIDATED
const E_DEVICE_INVALIDATED: u32 = 0x88890004;

// ─── COM Completion Handler ─────────────────────────────────────────────────

/// The event the completion handler signals when activation finishes.
struct ActivationEvent(HANDLE);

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
        let _ = unsafe { SetEvent(self.event.0) };
        Ok(())
    }
}

// ─── WasapiSource ───────────────────────────────────────────────────────────

/// Single-use WASAPI process loopback capture source.
///
/// Create a new instance for each capture session.
pub struct WasapiSource {
    pid: u32,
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
    /// Create a new WASAPI source targeting the given process ID.
    pub fn new(pid: u32) -> Self {
        Self {
            pid,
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
        let pid = self.pid;
        let buffer_ms = self.buffer_ms;

        let join_handle = std::thread::Builder::new()
            .name("wasapi-capture".to_string())
            .spawn(move || {
                capture_thread(pid, buffer_ms, sink, cancel_clone, error_tx, format_tx);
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

fn capture_thread(
    pid: u32,
    buffer_ms: u32,
    sink: Arc<dyn AudioSink>,
    cancel: CancellationToken,
    error_tx: tokio::sync::mpsc::Sender<CaptureError>,
    format_tx: std::sync::mpsc::Sender<AudioFormat>,
) {
    // 1. COM init
    if let Err(e) = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.ok() {
        log::error!("Failed to initialize COM: {}", e);
        let _ = error_tx.try_send(CaptureError::Platform(format!("COM init failed: {}", e)));
        return;
    }

    let result = capture_thread_inner(pid, buffer_ms, sink, &cancel, &error_tx, format_tx);

    // COM cleanup (always runs)
    unsafe { CoUninitialize() };

    if let Err(e) = result {
        log::error!("Capture thread error: {}", e);
        let _ = error_tx.try_send(e);
    }
}

fn capture_thread_inner(
    pid: u32,
    buffer_ms: u32,
    sink: Arc<dyn AudioSink>,
    cancel: &CancellationToken,
    _error_tx: &tokio::sync::mpsc::Sender<CaptureError>,
    format_tx: std::sync::mpsc::Sender<AudioFormat>,
) -> Result<(), CaptureError> {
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
                .map_err(|e| CaptureError::Platform(format!("CreateEvent failed: {}", e)))?
        };
        unsafe {
            audio_client
                .SetEventHandle(evt)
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
    let mmcss_handle = elevate_thread_mmcss();

    // 5. Start capture
    unsafe {
        audio_client
            .Start()
            .map_err(|e| CaptureError::Platform(format!("IAudioClient::Start failed: {}", e)))?;
    }

    log::info!("WASAPI capture started for PID {}", pid);

    // 6. Open process handle for exit detection
    // WASAPI keeps returning empty buffers after the process exits, so we must
    // actively monitor the process handle (becomes signaled on termination).
    let process_handle = unsafe { OpenProcess(PROCESS_SYNCHRONIZE, false, pid) }
        .map_err(|e| CaptureError::Platform(format!("OpenProcess({}) failed: {}", pid, e)))?;

    // 7. Capture loop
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
        // Check if target process has exited (non-blocking)
        if unsafe { WaitForSingleObject(process_handle, 0) } == WAIT_OBJECT_0 {
            log::info!("Target process {} exited, stopping capture", pid);
            let _ = unsafe { CloseHandle(process_handle) };
            let _ = unsafe { audio_client.Stop() };
            revert_mmcss(mmcss_handle);
            if let Some(evt) = capture_event {
                let _ = unsafe { CloseHandle(evt) };
            }
            return Err(CaptureError::ProcessExited);
        }

        if let Some(evt) = capture_event {
            let wait_result = unsafe { WaitForSingleObject(evt, 200) };
            if wait_result != WAIT_OBJECT_0 {
                continue;
            }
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

            match hr {
                Ok(()) => {}
                Err(e) => {
                    let code = e.code().0 as u32;
                    if code == E_DEVICE_INVALIDATED {
                        log::warn!("Audio device invalidated during capture");
                        let _ = unsafe { CloseHandle(process_handle) };
                        let _ = unsafe { audio_client.Stop() };
                        revert_mmcss(mmcss_handle);
                        if let Some(evt) = capture_event {
                            let _ = unsafe { CloseHandle(evt) };
                        }
                        return Err(CaptureError::DeviceDisconnected);
                    }
                    // No more data available, break inner loop
                    break;
                }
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
                    if buffer as usize % std::mem::align_of::<f32>() != 0 {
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

    // 8. Cleanup
    let _ = unsafe { CloseHandle(process_handle) };
    let _ = unsafe { audio_client.Stop() };
    revert_mmcss(mmcss_handle);
    if let Some(evt) = capture_event {
        let _ = unsafe { CloseHandle(evt) };
    }

    log::info!("WASAPI capture stopped for PID {}", pid);
    Ok(())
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
                    let code = e.code().0 as u32;
                    log::debug!("Initialize failed: flags={} → 0x{:08X}", flag_desc, code);
                    if code == E_ALREADY_INITIALIZED {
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
        let event = CreateEventW(None, false, false, None)?;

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

        // Wait for completion (up to 5 seconds)
        let wait_result = WaitForSingleObject(event, 5000);

        // Close activation event handle. If the CompletionHandler fires after
        // timeout, its SetEvent() on the closed handle simply returns an error
        // (no crash/UB). The COM runtime releases the handler when its ref
        // count reaches zero. We never access handler fields after the timeout
        // return, so there is no data race.
        let _ = CloseHandle(event);

        if wait_result != WAIT_OBJECT_0 {
            return Err(windows::core::Error::from(HRESULT(-1)));
        }

        let inner: &CompletionHandler = handler.as_impl();
        let guard = inner.result.lock().unwrap_or_else(|e| e.into_inner());
        match guard.0.as_ref() {
            Some(Ok(client)) => Ok(client.clone()),
            Some(Err(e)) => Err(e.clone()),
            None => Err(windows::core::Error::from(HRESULT(-1))),
        }
    }
}

// ─── MMCSS ──────────────────────────────────────────────────────────────────

fn elevate_thread_mmcss() -> Option<HANDLE> {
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
                Some(h)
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

fn revert_mmcss(handle: Option<HANDLE>) {
    if let Some(h) = handle {
        let _ = unsafe { AvRevertMmThreadCharacteristics(h) };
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
