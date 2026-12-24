//! Whether a recording is linked to the one stream it was asked to hear.
//!
//! On PipeWire the session manager makes the link. When the app's stream is
//! gone by then, WirePlumber 0.4.8 and `pipewire-media-session` link the
//! recording to the default source instead, which is mostly the microphone,
//! whatever it asked for. So no sample is used before the server has said what
//! the recording hears.

/// The sound system behind the server. Each tells differently what a recording
/// hears.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum System {
    PulseAudio,
    PipeWire,
    /// It gives itself no name, so nothing shows what a recording hears.
    Unknown,
}

impl System {
    /// From the name the server gives itself. PipeWire's is "PulseAudio (on
    /// PipeWire 1.4.2)".
    pub(crate) fn of(server_name: Option<&str>) -> Self {
        match server_name {
            Some(name) if name.contains("PipeWire") => Self::PipeWire,
            Some(_) => Self::PulseAudio,
            None => Self::Unknown,
        }
    }
}

/// The source that carries everything a sink plays.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Monitor {
    pub(crate) index: u32,
    pub(crate) name: String,
}

/// What the server says of a recording.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Link {
    /// The device it told when it created the recording.
    pub(crate) device: Option<String>,
    /// The source it names for the recording now.
    pub(crate) source: Option<u32>,
}

impl Link {
    /// Whether this is a link to one stream that plays on the sink of
    /// `monitor`, and to no device.
    pub(crate) fn is_to_stream(&self, system: System, monitor: &Monitor) -> bool {
        if self.device.as_deref() != Some(monitor.name.as_str()) {
            return false;
        }
        match system {
            // It names a source only for a recording that hears a device, and
            // it answers only once there is a link.
            System::PipeWire => self.source.is_none(),
            // It refuses a recording whose stream is gone, and names the
            // monitor for one that is linked.
            System::PulseAudio => self.source == Some(monitor.index),
            System::Unknown => false,
        }
    }
}

/// How often one stream of the app could not be recorded since it last was.
#[derive(Debug, Default)]
pub(crate) struct Failures(u8);

impl Failures {
    /// A stream can move or end while it is being linked, so one failure says
    /// little. Three in a row mean that this system will not do it.
    const MOST: u8 = 3;

    /// Counts a recording that ended. `was_confirmed` is whether it was linked
    /// before that.
    pub(crate) fn count(&mut self, was_confirmed: bool) {
        self.0 = if was_confirmed { 0 } else { self.0 + 1 };
    }

    /// Whether to stop trying.
    pub(crate) fn are_too_many(&self) -> bool {
        self.0 >= Self::MOST
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SPEAKERS: u32 = 7;
    const MICROPHONE: u32 = 9;

    fn is_confirmed(system: System, device: Option<&str>, source: Option<u32>) -> bool {
        let monitor = Monitor {
            index: SPEAKERS,
            name: "speakers.monitor".into(),
        };
        let device = device.map(str::to_owned);
        Link { device, source }.is_to_stream(system, &monitor)
    }

    #[test]
    fn the_system_is_told_by_the_servers_name() {
        for (name, system) in [
            (Some("pulseaudio"), System::PulseAudio),
            (Some("PulseAudio (on PipeWire 0.3.48)"), System::PipeWire),
            (Some("PulseAudio (on PipeWire 1.4.2)"), System::PipeWire),
            (None, System::Unknown),
        ] {
            assert_eq!(System::of(name), system, "{name:?}");
        }
    }

    #[test]
    fn a_link_to_the_apps_stream_is_confirmed() {
        let device = Some("speakers.monitor");
        assert!(is_confirmed(System::PulseAudio, device, Some(SPEAKERS)));
        assert!(is_confirmed(System::PipeWire, device, None));
    }

    #[test]
    fn a_link_to_the_microphone_is_not() {
        for system in [System::PulseAudio, System::PipeWire] {
            // Told both times, only when it was created, or only since then.
            for (device, source) in [
                (Some("microphone"), Some(MICROPHONE)),
                (Some("microphone"), None),
                (Some("speakers.monitor"), Some(MICROPHONE)),
                (None, Some(MICROPHONE)),
            ] {
                assert!(
                    !is_confirmed(system, device, source),
                    "{system:?} {device:?} {source:?}"
                );
            }
        }
    }

    /// It would hear every app on it.
    #[test]
    fn a_link_to_the_whole_output_is_not_on_pipewire() {
        let device = Some("speakers.monitor");
        assert!(!is_confirmed(System::PipeWire, device, Some(SPEAKERS)));
    }

    #[test]
    fn a_link_that_the_server_does_not_tell_is_not() {
        assert!(!is_confirmed(System::PipeWire, None, None));
        assert!(!is_confirmed(System::PulseAudio, None, None));
        assert!(!is_confirmed(
            System::PulseAudio,
            Some("speakers.monitor"),
            None
        ));
    }

    /// Each system's own answer means something else on the other.
    #[test]
    fn no_link_is_confirmed_on_an_unknown_system() {
        let device = Some("speakers.monitor");
        assert!(!is_confirmed(System::Unknown, device, Some(SPEAKERS)));
        assert!(!is_confirmed(System::Unknown, device, None));
    }

    /// The app moved between the question for its sink and the recording.
    #[test]
    fn a_link_on_another_output_is_not() {
        let device = Some("headphones.monitor");
        assert!(!is_confirmed(System::PulseAudio, device, Some(8)));
        assert!(!is_confirmed(System::PipeWire, device, None));
    }

    #[test]
    fn three_failures_in_a_row_are_too_many() {
        let mut failures = Failures::default();
        for _ in 0..2 {
            failures.count(false);
            assert!(!failures.are_too_many());
        }
        failures.count(false);
        assert!(failures.are_too_many());
    }

    #[test]
    fn a_confirmed_link_starts_the_count_anew() {
        let mut failures = Failures::default();
        for confirmed in [false, false, true, false, false] {
            failures.count(confirmed);
            assert!(!failures.are_too_many());
        }
    }
}
