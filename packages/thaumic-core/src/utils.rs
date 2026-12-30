//! General utilities shared across the application.

use std::time::{SystemTime, UNIX_EPOCH};

use crate::model::parse_speaker_monitor_switch;

// ─────────────────────────────────────────────────────────────────────────────
// Time Utilities
// ─────────────────────────────────────────────────────────────────────────────

/// Returns the current Unix timestamp in milliseconds.
///
/// Returns 0 if the system clock is before the Unix epoch (shouldn't happen in practice).
#[must_use]
pub fn now_millis() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

// ─────────────────────────────────────────────────────────────────────────────
// IP Address Validation
// ─────────────────────────────────────────────────────────────────────────────

use std::net::{IpAddr, Ipv4Addr};

use crate::error::ErrorCode;

/// Error returned when an IP address is not valid for a Sonos speaker.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum IpValidationError {
    /// Not an IP address at all.
    NotAnAddress,
    /// IPv6 addresses are not supported (Sonos uses IPv4).
    Ipv6NotSupported,
    /// Loopback address (127.x.x.x).
    Loopback,
    /// Unspecified address (0.0.0.0).
    Unspecified,
    /// Broadcast address (255.255.255.255).
    Broadcast,
    /// Multicast address (224.0.0.0/4).
    Multicast,
    /// Link-local address (169.254.x.x).
    LinkLocal,
}

impl ErrorCode for IpValidationError {
    /// Returns the error code string for API responses.
    ///
    /// Desktop UI expects `"invalid_ip"` for all validation errors.
    fn code(&self) -> &'static str {
        "invalid_ip"
    }
}

impl IpValidationError {
    /// Returns a human-readable description of the error.
    #[must_use]
    pub fn message(&self) -> &'static str {
        match self {
            Self::NotAnAddress => "Invalid IP address format",
            Self::Ipv6NotSupported => "IPv6 addresses are not supported; Sonos speakers use IPv4",
            Self::Loopback => "Loopback addresses cannot be Sonos speakers",
            Self::Unspecified => "Unspecified address (0.0.0.0) is not valid",
            Self::Broadcast => "Broadcast addresses cannot be Sonos speakers",
            Self::Multicast => "Multicast addresses cannot be Sonos speakers",
            Self::LinkLocal => "Link-local addresses (169.254.x.x) cannot be Sonos speakers",
        }
    }
}

impl std::fmt::Display for IpValidationError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.message())
    }
}

impl std::error::Error for IpValidationError {}

/// Holds an address to what a Sonos speaker can have: an IPv4 one that is not
/// special (loopback, multicast, link-local and the like).
fn validate_speaker_ip(ip: &IpAddr) -> Result<Ipv4Addr, IpValidationError> {
    let ipv4 = match ip {
        IpAddr::V4(v4) => *v4,
        IpAddr::V6(_) => return Err(IpValidationError::Ipv6NotSupported),
    };

    if ipv4.is_loopback() {
        return Err(IpValidationError::Loopback);
    }
    if ipv4.is_unspecified() {
        return Err(IpValidationError::Unspecified);
    }
    if ipv4.is_broadcast() {
        return Err(IpValidationError::Broadcast);
    }
    if ipv4.is_multicast() {
        return Err(IpValidationError::Multicast);
    }
    if ipv4.is_link_local() {
        return Err(IpValidationError::LinkLocal);
    }

    Ok(ipv4)
}

/// Reads a Sonos speaker's address out of what someone typed or pasted.
///
/// It takes the bare address, or a URL or `host:port` that holds it
/// (`http://192.168.1.100:1400/xml/device_description.xml`), and holds the
/// address to what a speaker can have: IPv4, and not special (loopback,
/// multicast, link-local and the like).
///
/// # Examples
///
/// ```
/// use thaumic_core::parse_speaker_ip;
///
/// let ip = parse_speaker_ip("http://192.168.1.100:1400/").unwrap();
/// assert_eq!(ip.to_string(), "192.168.1.100");
/// assert!(parse_speaker_ip("127.0.0.1").is_err());
/// ```
pub fn parse_speaker_ip(input: &str) -> Result<Ipv4Addr, IpValidationError> {
    let ip: IpAddr = host_of(input)
        .parse()
        .map_err(|_| IpValidationError::NotAnAddress)?;
    validate_speaker_ip(&ip)
}

/// The host in `input`, without any scheme, port, path or IPv6 brackets.
fn host_of(input: &str) -> &str {
    let s = input.trim();
    let s = s
        .strip_prefix("http://")
        .or_else(|| s.strip_prefix("https://"))
        .unwrap_or(s);
    let s = s.split('/').next().unwrap_or(s);
    if let Some((host, _)) = s.strip_prefix('[').and_then(|s| s.split_once(']')) {
        return host;
    }
    // One colon parts a port from its host; more make a bare IPv6 address.
    match s.split_once(':') {
        Some((host, port)) if !port.is_empty() && port.bytes().all(|b| b.is_ascii_digit()) => host,
        _ => s,
    }
}

/// Environment variable that, when set, stops the process and its audio
/// threads from raising their own scheduling priority.
pub const NO_PRIORITY_BOOST_ENV: &str = "THAUMIC_NO_PRIORITY_BOOST";

/// Whether priority boosting has been switched off for this process.
///
/// A diagnostic switch: on a small machine, a process at high priority with
/// its audio threads registered for pro-audio scheduling can starve the very
/// browser it is capturing, and the captured audio then carries the browser's
/// dropouts. Running without the boost tells the two apart.
pub fn priority_boost_disabled() -> bool {
    env_switch(NO_PRIORITY_BOOST_ENV)
}

/// Environment variable that turns the low-delay mode on for the whole
/// companion: `on` or `off` (also `true`/`false`, `1`/`0`, `yes`/`no`).
pub const LOW_DELAY_ENV: &str = "THAUMIC_LOW_DELAY";

/// Whether the low-delay mode has been switched on for this process (see
/// [`crate::StreamingConfig::low_delay`]).
pub fn low_delay_enabled() -> bool {
    std::env::var(LOW_DELAY_ENV).is_ok_and(|raw| turns_low_delay_on(&raw))
}

/// Whether `raw`, the value of [`LOW_DELAY_ENV`], turns the mode on. One that
/// cannot be read as on or off is ignored with a warning.
fn turns_low_delay_on(raw: &str) -> bool {
    let on = parse_speaker_monitor_switch(raw);
    if on.is_none() && !raw.trim().is_empty() {
        log::warn!("Ignoring {LOW_DELAY_ENV}={raw:?}: expected on or off");
    }
    on.unwrap_or(false)
}

/// Whether the environment variable `name` is set to anything but an empty
/// value or `0`.
pub(crate) fn env_switch(name: &str) -> bool {
    std::env::var_os(name).is_some_and(|v| !v.is_empty() && v != "0")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn low_delay_is_on_only_for_a_value_that_says_so() {
        for on in ["1", "on", "true"] {
            assert!(turns_low_delay_on(on), "{on:?}");
        }
        for off in ["", " ", "0", "off", "false", "maybe"] {
            assert!(!turns_low_delay_on(off), "{off:?}");
        }
    }

    #[test]
    fn a_speaker_ip_is_read_out_of_what_was_typed_or_pasted() {
        for typed in [
            "192.168.1.100",
            "  192.168.1.100  ",
            "192.168.1.100:1400",
            "http://192.168.1.100",
            "https://192.168.1.100/",
            "http://192.168.1.100:1400/xml/device_description.xml",
        ] {
            assert_eq!(
                parse_speaker_ip(typed),
                Ok(Ipv4Addr::new(192, 168, 1, 100)),
                "{typed}"
            );
        }
    }

    #[test]
    fn an_ipv6_address_is_known_for_one() {
        for typed in [
            "::1",
            "fe80::1",
            "[::1]",
            "[::1]:8080",
            "http://[::1]:8080/",
        ] {
            assert_eq!(
                parse_speaker_ip(typed),
                Err(IpValidationError::Ipv6NotSupported),
                "{typed}"
            );
        }
    }

    #[test]
    fn what_holds_no_address_is_refused() {
        for typed in [
            "",
            "kitchen",
            "192.168.1",
            "192.168.001.100",
            "192.168.1.100:",
        ] {
            assert_eq!(
                parse_speaker_ip(typed),
                Err(IpValidationError::NotAnAddress),
                "{typed}"
            );
        }
    }

    #[test]
    fn test_validate_speaker_ip_valid_private() {
        let ip: IpAddr = "192.168.1.100".parse().unwrap();
        let result = validate_speaker_ip(&ip);
        assert!(result.is_ok());
        assert_eq!(result.unwrap().to_string(), "192.168.1.100");
    }

    #[test]
    fn test_validate_speaker_ip_valid_public() {
        let ip: IpAddr = "8.8.8.8".parse().unwrap();
        assert!(validate_speaker_ip(&ip).is_ok());
    }

    #[test]
    fn test_validate_speaker_ip_ipv6_rejected() {
        let ip: IpAddr = "::1".parse().unwrap();
        assert_eq!(
            validate_speaker_ip(&ip),
            Err(IpValidationError::Ipv6NotSupported)
        );
    }

    #[test]
    fn test_validate_speaker_ip_ipv6_global_rejected() {
        let ip: IpAddr = "2001:db8::1".parse().unwrap();
        assert_eq!(
            validate_speaker_ip(&ip),
            Err(IpValidationError::Ipv6NotSupported)
        );
    }

    #[test]
    fn test_validate_speaker_ip_loopback() {
        let ip: IpAddr = "127.0.0.1".parse().unwrap();
        assert_eq!(validate_speaker_ip(&ip), Err(IpValidationError::Loopback));
    }

    #[test]
    fn test_validate_speaker_ip_loopback_range() {
        let ip: IpAddr = "127.255.255.255".parse().unwrap();
        assert_eq!(validate_speaker_ip(&ip), Err(IpValidationError::Loopback));
    }

    #[test]
    fn test_validate_speaker_ip_unspecified() {
        let ip: IpAddr = "0.0.0.0".parse().unwrap();
        assert_eq!(
            validate_speaker_ip(&ip),
            Err(IpValidationError::Unspecified)
        );
    }

    #[test]
    fn test_validate_speaker_ip_broadcast() {
        let ip: IpAddr = "255.255.255.255".parse().unwrap();
        assert_eq!(validate_speaker_ip(&ip), Err(IpValidationError::Broadcast));
    }

    #[test]
    fn test_validate_speaker_ip_multicast() {
        let ip: IpAddr = "224.0.0.1".parse().unwrap();
        assert_eq!(validate_speaker_ip(&ip), Err(IpValidationError::Multicast));
    }

    #[test]
    fn test_validate_speaker_ip_multicast_range() {
        let ip: IpAddr = "239.255.255.255".parse().unwrap();
        assert_eq!(validate_speaker_ip(&ip), Err(IpValidationError::Multicast));
    }

    #[test]
    fn test_validate_speaker_ip_link_local() {
        let ip: IpAddr = "169.254.1.1".parse().unwrap();
        assert_eq!(validate_speaker_ip(&ip), Err(IpValidationError::LinkLocal));
    }

    #[test]
    fn test_validate_speaker_ip_link_local_range() {
        let ip: IpAddr = "169.254.254.254".parse().unwrap();
        assert_eq!(validate_speaker_ip(&ip), Err(IpValidationError::LinkLocal));
    }

    #[test]
    fn test_ip_validation_error_code() {
        assert_eq!(IpValidationError::Ipv6NotSupported.code(), "invalid_ip");
        assert_eq!(IpValidationError::Loopback.code(), "invalid_ip");
        assert_eq!(IpValidationError::LinkLocal.code(), "invalid_ip");
    }

    #[test]
    fn test_ip_validation_error_message() {
        assert!(IpValidationError::Ipv6NotSupported
            .message()
            .contains("IPv6"));
        assert!(IpValidationError::Loopback.message().contains("Loopback"));
        assert!(IpValidationError::LinkLocal.message().contains("169.254"));
    }
}
