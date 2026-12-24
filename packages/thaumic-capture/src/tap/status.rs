//! What Core Audio says when a call does not work.

use std::fmt;

use thaumic_core::capture::CaptureError;

/// The user, or their administrator, has refused it: `kAudioDevicePermissionsError`.
const REFUSED: i32 = i32::from_be_bytes(*b"!hog");
/// `MACH_RCV_TIMED_OUT`: Core Audio gave up after 30 s, in which macOS asked
/// the user and got no answer.
const UNANSWERED: i32 = 0x1000_4003;

/// A call that did not work.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Failed {
    pub call: &'static str,
    pub status: i32,
}

impl Failed {
    /// Whether the user was asked and has not answered. What was asked about
    /// is dead then, and each further use of it takes another 30 s.
    pub(super) fn is_unanswered(self) -> bool {
        self.status == UNANSWERED
    }

    /// What it means where a new tap is made and checked.
    pub(super) fn of_a_new_tap(self) -> CaptureError {
        if self.status == REFUSED || self.is_unanswered() {
            log::warn!("[Tap] macOS does not let us hear other apps: {self}");
            return CaptureError::NotPermitted;
        }
        self.into()
    }
}

impl fmt::Display for Failed {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} says {}", self.call, self.status)?;
        // Most of its codes are four letters.
        let letters = self.status.to_be_bytes();
        if letters.iter().all(u8::is_ascii_graphic) {
            write!(f, " ('{}')", String::from_utf8_lossy(&letters))?;
        }
        Ok(())
    }
}

impl From<Failed> for CaptureError {
    fn from(failed: Failed) -> Self {
        Self::Platform(failed.to_string())
    }
}

/// Turns a status into a result.
#[cfg(target_os = "macos")]
pub(super) fn ok(call: &'static str, status: i32) -> Result<(), Failed> {
    match status {
        0 => Ok(()),
        status => Err(Failed { call, status }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The two numbers are those that macOS 15 and 26 gave.
    #[test]
    fn a_refusal_and_a_question_without_an_answer_are_not_permitted() {
        let error = |status| Failed { call: "it", status }.of_a_new_tap();
        assert!(matches!(error(560_492_391), CaptureError::NotPermitted));
        assert!(matches!(error(268_451_843), CaptureError::NotPermitted));
        assert!(matches!(error(-50), CaptureError::Platform(_)));
    }

    #[test]
    fn a_status_is_shown_as_its_letters_if_it_has_any() {
        let text = |status| Failed { call: "it", status }.to_string();
        assert_eq!(text(REFUSED), "it says 560492391 ('!hog')");
        assert_eq!(text(-50), "it says -50");
    }
}
