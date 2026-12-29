//! The container's health check: `ballaconme-server health` asks the server listening on this
//! machine for `/robots.txt` and succeeds on `200`.
//!
//! It needs no access key and no data folder, so the image needs no shell or HTTP client. The
//! route is static and cheap; it still answers through the router, so a server that accepts
//! connections but no longer answers is unhealthy.

use core::fmt;
use core::time::Duration;
use std::io::{self, Read, Write};
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr, TcpStream};

/// How long the health check waits to connect, to send and to read the answer: 3 s each.
pub const HEALTH_TIMEOUT: Duration = Duration::from_secs(3);

/// The most bytes of the answer the health check reads: its status line fits in far fewer.
const MOST_ANSWER_BYTES: u64 = 1024;

/// Why the server is not healthy.
#[derive(Debug)]
pub enum HealthError {
    /// No connection, or no answer in time.
    Unreachable(io::Error),
    /// An answer, but not `200`: its status line, or what came instead.
    Unhealthy(String),
}

impl fmt::Display for HealthError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Unreachable(error) => write!(f, "the server is unreachable: {error}"),
            Self::Unhealthy(status) => write!(f, "the server answered \"{status}\""),
        }
    }
}

impl std::error::Error for HealthError {}

/// The address to probe for a server listening on `listen`: the loopback address of the same
/// family when it listens on every address (`0.0.0.0` or `::`), else `listen` itself.
#[must_use]
pub fn probe_address(listen: SocketAddr) -> SocketAddr {
    let ip = match listen.ip() {
        IpAddr::V4(ip) if ip.is_unspecified() => IpAddr::V4(Ipv4Addr::LOCALHOST),
        IpAddr::V6(ip) if ip.is_unspecified() => IpAddr::V6(Ipv6Addr::LOCALHOST),
        ip => ip,
    };
    SocketAddr::new(ip, listen.port())
}

/// Asks the server listening on `listen` for `/robots.txt`, waiting at most `timeout` for each
/// step.
///
/// # Errors
///
/// Returns [`HealthError::Unreachable`] when it cannot connect or the answer does not come in
/// time, and [`HealthError::Unhealthy`] when the answer is not `200`.
pub fn check_health(listen: SocketAddr, timeout: Duration) -> Result<(), HealthError> {
    let address = probe_address(listen);
    let mut stream =
        TcpStream::connect_timeout(&address, timeout).map_err(HealthError::Unreachable)?;
    stream
        .set_read_timeout(Some(timeout))
        .and_then(|()| stream.set_write_timeout(Some(timeout)))
        .map_err(HealthError::Unreachable)?;
    let request =
        format!("GET /robots.txt HTTP/1.1\r\nHost: {address}\r\nConnection: close\r\n\r\n");
    stream
        .write_all(request.as_bytes())
        .map_err(HealthError::Unreachable)?;
    let mut answer = Vec::new();
    stream
        .take(MOST_ANSWER_BYTES)
        .read_to_end(&mut answer)
        .map_err(HealthError::Unreachable)?;
    let text = String::from_utf8_lossy(&answer);
    let status_line = text.lines().next().unwrap_or_default().trim();
    let mut parts = status_line.split_whitespace();
    let is_http = parts
        .next()
        .is_some_and(|version| version.starts_with("HTTP/1."));
    if is_http && parts.next() == Some("200") {
        Ok(())
    } else if status_line.is_empty() {
        Err(HealthError::Unhealthy("(no answer)".to_owned()))
    } else {
        Err(HealthError::Unhealthy(status_line.to_owned()))
    }
}

#[cfg(test)]
mod tests {
    use std::net::TcpListener;
    use std::thread;

    use super::*;
    use crate::local::LocalServer;

    const SHORT: Duration = Duration::from_millis(500);

    /// A listener on `127.0.0.1` that accepts one connection, reads the request, and does
    /// what `answer` says with it.
    fn listener_answering(answer: impl FnOnce(TcpStream) + Send + 'static) -> SocketAddr {
        let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let address = listener.local_addr().unwrap();
        thread::spawn(move || {
            if let Ok((mut stream, _)) = listener.accept() {
                let mut request = [0_u8; 512];
                let _ = stream.read(&mut request);
                answer(stream);
            }
        });
        address
    }

    fn answering_with(bytes: &'static [u8]) -> SocketAddr {
        listener_answering(move |mut stream| {
            let _ = stream.write_all(bytes);
        })
    }

    #[test]
    fn is_healthy_when_the_server_answers_its_robots_file() {
        let folder = tempfile::tempdir().unwrap();
        let server = LocalServer::start(folder.path()).unwrap();
        let address: SocketAddr = server
            .base_url()
            .trim_start_matches("http://")
            .trim_end_matches('/')
            .parse()
            .unwrap();
        check_health(address, HEALTH_TIMEOUT).unwrap();
    }

    #[test]
    fn is_healthy_on_an_http_1_0_answer_of_200() {
        let address = answering_with(b"HTTP/1.0 200 OK\r\n\r\nUser-agent: *\n");
        check_health(address, SHORT).unwrap();
    }

    #[test]
    fn is_unreachable_when_nothing_listens() {
        let address = TcpListener::bind(("127.0.0.1", 0))
            .unwrap()
            .local_addr()
            .unwrap();
        let error = check_health(address, SHORT).unwrap_err();
        assert!(matches!(error, HealthError::Unreachable(_)), "{error}");
    }

    #[test]
    fn is_unreachable_when_the_answer_never_comes() {
        let address = listener_answering(|stream| {
            thread::sleep(Duration::from_secs(2));
            drop(stream);
        });
        let error = check_health(address, Duration::from_millis(200)).unwrap_err();
        assert!(matches!(error, HealthError::Unreachable(_)), "{error}");
    }

    #[test]
    fn is_unhealthy_when_the_server_answers_another_status() {
        let address = answering_with(b"HTTP/1.1 503 Service Unavailable\r\n\r\n");
        let error = check_health(address, SHORT).unwrap_err();
        assert!(
            matches!(&error, HealthError::Unhealthy(line) if line == "HTTP/1.1 503 Service Unavailable"),
            "{error}"
        );
    }

    #[test]
    fn is_unhealthy_when_the_answer_is_not_http() {
        let address = answering_with(b"200 hello\r\n");
        let error = check_health(address, SHORT).unwrap_err();
        assert!(
            matches!(&error, HealthError::Unhealthy(line) if line == "200 hello"),
            "{error}"
        );
    }

    #[test]
    fn is_unhealthy_when_the_connection_closes_without_an_answer() {
        let address = listener_answering(drop);
        let error = check_health(address, SHORT).unwrap_err();
        assert!(
            matches!(&error, HealthError::Unhealthy(line) if line == "(no answer)"),
            "{error}"
        );
    }

    #[test]
    fn probes_the_loopback_address_of_a_server_listening_everywhere() {
        let v4: SocketAddr = "0.0.0.0:8080".parse().unwrap();
        let v6: SocketAddr = "[::]:8080".parse().unwrap();
        assert_eq!(probe_address(v4), "127.0.0.1:8080".parse().unwrap());
        assert_eq!(probe_address(v6), "[::1]:8080".parse().unwrap());
    }

    #[test]
    fn probes_a_specific_listen_address_as_it_is() {
        let specific: SocketAddr = "10.0.0.5:9000".parse().unwrap();
        let loopback: SocketAddr = "127.0.0.1:1".parse().unwrap();
        assert_eq!(probe_address(specific), specific);
        assert_eq!(probe_address(loopback), loopback);
    }

    #[test]
    fn tells_why_it_is_not_healthy() {
        let unreachable = HealthError::Unreachable(io::Error::from(io::ErrorKind::TimedOut));
        let unhealthy = HealthError::Unhealthy("HTTP/1.1 500 Internal Server Error".into());
        assert!(
            unreachable
                .to_string()
                .starts_with("the server is unreachable")
        );
        assert_eq!(
            unhealthy.to_string(),
            "the server answered \"HTTP/1.1 500 Internal Server Error\""
        );
    }
}
