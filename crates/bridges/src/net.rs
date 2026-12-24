//! What the bridges share: time limits, hosts that count as near, and telling a
//! certificate problem from a lost connection.

use std::error::Error;
use std::io;
use std::net::IpAddr;
use std::time::Duration;

use tokio_rustls::rustls;

/// How long a step that moves `bytes` may take: enough for a line that manages
/// 16 KB a second, and an end for one that is dead.
pub fn allowance(bytes: usize) -> Duration {
    Duration::from_secs(30 + (bytes >> 14) as u64)
}

pub fn is_loopback(host: &str) -> bool {
    match ip(host) {
        Some(ip) => ip.is_loopback(),
        None => {
            let host = host.to_ascii_lowercase();
            host == "localhost" || host.ends_with(".localhost")
        }
    }
}

/// An address that only means something inside the user's own network.
pub fn is_private(host: &str) -> bool {
    match ip(host) {
        Some(IpAddr::V4(ip)) => ip.is_private(),
        Some(IpAddr::V6(ip)) => ip.is_unique_local(),
        None => host.to_ascii_lowercase().ends_with(".local"),
    }
}

fn ip(host: &str) -> Option<IpAddr> {
    host.trim_matches(['[', ']']).parse::<IpAddr>().ok().map(|ip| ip.to_canonical())
}

/// Whether a connection failed because of the certificate the server showed.
pub fn is_untrusted(error: &(dyn Error + 'static)) -> bool {
    let mut next = Some(error);
    while let Some(error) = next {
        if let Some(tls) = error.downcast_ref::<rustls::Error>() {
            return matches!(tls, rustls::Error::InvalidCertificate(_));
        }
        // `source` of an I/O error skips the error it wraps.
        next = match error.downcast_ref::<io::Error>().and_then(io::Error::get_ref) {
            Some(inner) => Some(inner),
            None => error.source(),
        };
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tells_near_hosts_from_far_ones() {
        for host in ["127.0.0.1", "127.8.8.8", "[::1]", "::1", "LOCALHOST", "a.localhost"] {
            assert!(is_loopback(host), "{host}");
        }
        for host in ["10.1.2.3", "172.16.0.1", "192.168.1.5", "[fd00::1]", "nas.local"] {
            assert!(is_private(host) && !is_loopback(host), "{host}");
        }
        for host in ["8.8.8.8", "172.32.0.1", "[2001:db8::1]", "local", "localhost.example.org"] {
            assert!(!is_private(host) && !is_loopback(host), "{host}");
        }
    }

    #[test]
    fn finds_a_certificate_problem_inside_an_io_error() {
        let bad = rustls::Error::InvalidCertificate(rustls::CertificateError::UnknownIssuer);
        assert!(is_untrusted(&io::Error::other(io::Error::other(bad))));
        assert!(!is_untrusted(&io::Error::other(rustls::Error::DecryptError)));
        assert!(!is_untrusted(&io::Error::from(io::ErrorKind::ConnectionReset)));
    }
}
