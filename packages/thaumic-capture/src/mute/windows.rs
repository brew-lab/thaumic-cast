//! The outputs of Windows.

use std::path::Path;
use std::sync::mpsc::Sender;

use thaumic_core::capture::CaptureError;
use windows::core::{implement, Result, GUID, HSTRING, PCWSTR};
use windows::Win32::Foundation::PROPERTYKEY;
use windows::Win32::Media::Audio::Endpoints::{
    IAudioEndpointVolume, IAudioEndpointVolumeCallback, IAudioEndpointVolumeCallback_Impl,
};
use windows::Win32::Media::Audio::{
    eConsole, eRender, EDataFlow, ERole, IMMDeviceEnumerator, IMMNotificationClient,
    IMMNotificationClient_Impl, MMDeviceEnumerator, AUDIO_VOLUME_NOTIFICATION_DATA, DEVICE_STATE,
};
use windows::Win32::System::Com::{CoCreateInstance, CLSCTX_ALL, COINIT_MULTITHREADED};

use super::rules::{Copy, Muter, Outputs, Record};
use super::{Ask, ComputerMute};
use crate::process::{take_string, Com, Process};

/// The debts of the mute, in the app's data folder.
const FILE: &str = "pc-mute.json";

/// Windows' error for "there is no such device".
const NOT_FOUND: windows::core::HRESULT = windows::core::HRESULT(0x8007_0490_u32 as i32);

/// Starts the mute's thread, which first undoes what an earlier run left.
pub(crate) fn start(app_data_dir: &Path) -> std::result::Result<ComputerMute, CaptureError> {
    let path = app_data_dir.join(FILE);
    ComputerMute::start(move |look, shown| {
        let me = Copy {
            pid: std::process::id(),
            created: created(std::process::id()).unwrap_or_default(),
        };
        let is_running = |copy: &Copy| created(copy.pid) == Some(copy.created);
        Ok(Muter::new(
            WindowsOutputs::open(look).map_err(failed)?,
            Record::new(path, me),
            is_running,
            shown,
        ))
    })
}

fn created(pid: u32) -> Option<u64> {
    Process::look(pid)?.created()
}

fn failed(error: windows::core::Error) -> CaptureError {
    CaptureError::Platform(error.to_string())
}

struct WindowsOutputs {
    devices: IMMDeviceEnumerator,
    notices: Notices,
    /// Told of changes of the outputs. Windows keeps no reference to it, so it
    /// has to be kept here until it is unregistered.
    client: IMMNotificationClient,
    /// The output whose mute is being told of.
    watched: Option<Watched>,
    _com: Com,
}

struct Watched {
    output: String,
    volume: IAudioEndpointVolume,
    notices: IAudioEndpointVolumeCallback,
}

impl Drop for Watched {
    fn drop(&mut self) {
        // An output that has gone has nothing more to tell.
        let _ = unsafe { self.volume.UnregisterControlChangeNotify(&self.notices) };
    }
}

impl Drop for WindowsOutputs {
    fn drop(&mut self) {
        // Returns once no notice is being given any more.
        let _ = unsafe {
            self.devices
                .UnregisterEndpointNotificationCallback(&self.client)
        };
    }
}

impl WindowsOutputs {
    fn open(look: Sender<Ask>) -> Result<Self> {
        let com = Com::join(COINIT_MULTITHREADED)?;
        let devices: IMMDeviceEnumerator =
            unsafe { CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)? };
        let notices = Notices(look);
        let client: IMMNotificationClient = notices.clone().into();
        unsafe { devices.RegisterEndpointNotificationCallback(&client)? };
        Ok(Self {
            devices,
            notices,
            client,
            watched: None,
            _com: com,
        })
    }

    fn volume(&self, output: &str) -> Result<IAudioEndpointVolume> {
        unsafe {
            self.devices
                .GetDevice(&HSTRING::from(output))?
                .Activate(CLSCTX_ALL, None)
        }
    }

    fn watched(&self, output: &str) -> Result<Watched> {
        let volume = self.volume(output)?;
        let notices: IAudioEndpointVolumeCallback = self.notices.clone().into();
        unsafe { volume.RegisterControlChangeNotify(&notices)? };
        Ok(Watched {
            output: output.into(),
            volume,
            notices,
        })
    }
}

impl Outputs for WindowsOutputs {
    fn in_use(&self) -> std::result::Result<Option<String>, CaptureError> {
        unsafe {
            match self.devices.GetDefaultAudioEndpoint(eRender, eConsole) {
                Ok(device) => device.GetId().map(|id| Some(take_string(id))),
                Err(e) if e.code() == NOT_FOUND => Ok(None),
                Err(e) => Err(e),
            }
        }
        .map_err(failed)
    }

    fn is_muted(&self, output: &str) -> std::result::Result<bool, CaptureError> {
        let volume = self.volume(output).map_err(failed)?;
        let muted = unsafe { volume.GetMute() }.map_err(failed)?;
        Ok(muted.as_bool())
    }

    fn set_muted(&self, output: &str, muted: bool) -> std::result::Result<(), CaptureError> {
        let volume = self.volume(output).map_err(failed)?;
        unsafe { volume.SetMute(muted, &GUID::zeroed()) }.map_err(failed)
    }

    fn watch(&mut self, output: Option<&str>) {
        if self.watched.as_ref().map(|watched| watched.output.as_str()) == output {
            return;
        }
        self.watched = None;
        let Some(output) = output else { return };
        match self.watched(output) {
            Ok(watched) => self.watched = Some(watched),
            Err(e) => log::warn!("[Mute] Changes of the output's mute are not told of: {e}"),
        }
    }
}

/// Windows' notices. They arrive on its own threads and only post.
#[implement(IMMNotificationClient, IAudioEndpointVolumeCallback)]
#[derive(Clone)]
struct Notices(Sender<Ask>);

impl Notices {
    fn look(&self) -> Result<()> {
        let _ = self.0.send(Ask::Look);
        Ok(())
    }
}

impl IAudioEndpointVolumeCallback_Impl for Notices_Impl {
    fn OnNotify(&self, _: *mut AUDIO_VOLUME_NOTIFICATION_DATA) -> Result<()> {
        self.look()
    }
}

impl IMMNotificationClient_Impl for Notices_Impl {
    fn OnDeviceStateChanged(&self, _: &PCWSTR, _: DEVICE_STATE) -> Result<()> {
        self.look()
    }

    fn OnDeviceAdded(&self, _: &PCWSTR) -> Result<()> {
        Ok(())
    }

    fn OnDeviceRemoved(&self, _: &PCWSTR) -> Result<()> {
        Ok(())
    }

    fn OnDefaultDeviceChanged(&self, flow: EDataFlow, role: ERole, _: &PCWSTR) -> Result<()> {
        if flow == eRender && role == eConsole {
            return self.look();
        }
        Ok(())
    }

    fn OnPropertyValueChanged(&self, _: &PCWSTR, _: &PROPERTYKEY) -> Result<()> {
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use std::sync::mpsc::{channel, TryRecvError};

    use super::*;

    /// Only listens. Reads which output is in use, if there is one.
    #[test]
    fn the_outputs_are_told_of_until_they_are_dropped() {
        let (look, looks) = channel();
        let mut outputs = match WindowsOutputs::open(look) {
            Ok(outputs) => outputs,
            // A computer with no audio service, as one that only builds.
            Err(e) => return eprintln!("no outputs: {e}"),
        };
        let in_use = outputs.in_use().unwrap_or_default();
        outputs.watch(in_use.as_deref());
        unsafe {
            outputs
                .client
                .OnDefaultDeviceChanged(eRender, eConsole, None)
        }
        .unwrap();
        assert!(matches!(looks.try_recv(), Ok(Ask::Look)));
        drop(outputs);
        // Nobody is left to give a notice.
        while let Ok(Ask::Look) = looks.try_recv() {}
        assert!(matches!(looks.try_recv(), Err(TryRecvError::Disconnected)));
    }
}
