//! The server invitation: the line the product owner gives a teacher, the colleagues' server's
//! address with the access key in its fragment.

use core::fmt;

use crate::access_key::{AccessKey, AccessKeyError};

/// Why a line is not a server invitation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum InvitationError {
    /// The line is not an `https://` address of a server (or `http://` of this computer, for
    /// tests): a missing or wrong scheme, a path, a query, a user name, an invalid host or port.
    NotAnAddress,
    /// The address has no access key after its `#`.
    NoKey,
    /// The access key is not one: incomplete or mistyped.
    Key(AccessKeyError),
}

impl fmt::Display for InvitationError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotAnAddress => write!(f, "the invitation is not the address of a server"),
            Self::NoKey => write!(f, "the invitation holds no access key"),
            Self::Key(error) => error.fmt(f),
        }
    }
}

impl std::error::Error for InvitationError {}

/// The address of the colleagues' server: `https://` and a host name with an optional port.
/// Plain `http://` is accepted for this computer only (`localhost`, `127.0.0.1`, `[::1]`), for
/// tests: an access key never crosses the network unencrypted.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ServerAddress {
    secure: bool,
    /// The host, in lower case, with its port when one was given.
    authority: String,
}

impl ServerAddress {
    /// The address written as `text`: `https://host[:port]`, with or without a final `/`.
    ///
    /// # Errors
    ///
    /// Returns [`InvitationError::NotAnAddress`] for anything else.
    pub fn parse(text: &str) -> Result<Self, InvitationError> {
        let text = text.trim();
        let lower = text.to_ascii_lowercase();
        let (secure, rest) = if let Some(rest) = lower.strip_prefix("https://") {
            (true, rest)
        } else if let Some(rest) = lower.strip_prefix("http://") {
            (false, rest)
        } else {
            return Err(InvitationError::NotAnAddress);
        };
        let authority = rest.strip_suffix('/').unwrap_or(rest);
        let (host, port) = split_port(authority).ok_or(InvitationError::NotAnAddress)?;
        if !is_host(host) || port.is_some_and(|port| !is_port(port)) {
            return Err(InvitationError::NotAnAddress);
        }
        if !secure && !is_loopback(host) {
            return Err(InvitationError::NotAnAddress);
        }
        Ok(Self {
            secure,
            authority: authority.to_owned(),
        })
    }

    /// The host and port, as the dialog shows it: `ballaconme.203-0-113-7.sslip.io`.
    #[must_use]
    pub fn host(&self) -> &str {
        &self.authority
    }

    /// The base of every address of the server's API: `https://host[:port]`.
    #[must_use]
    pub fn base_url(&self) -> String {
        let scheme = if self.secure { "https" } else { "http" };
        format!("{scheme}://{}", self.authority)
    }
}

impl fmt::Display for ServerAddress {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.base_url())
    }
}

/// The **server invitation**: `https://<host>/#<access key>`, as one line. A browser never sends
/// the fragment, so opening the line by mistake shows the server's page without the key.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ServerInvitation {
    server: ServerAddress,
    key: AccessKey,
}

impl ServerInvitation {
    /// The invitation written in `line`, as pasted or typed: spaces around it, the case of the
    /// address and the case, spaces and dashes of the key do not count.
    ///
    /// # Errors
    ///
    /// Returns [`InvitationError::NoKey`] without a `#` or nothing after it,
    /// [`InvitationError::NotAnAddress`] when the part before it is not a server's address, and
    /// [`InvitationError::Key`] when the key is incomplete or mistyped.
    pub fn parse(line: &str) -> Result<Self, InvitationError> {
        let line = line.trim();
        let (address, key) = line.split_once('#').ok_or(InvitationError::NoKey)?;
        if key.trim().is_empty() {
            return Err(InvitationError::NoKey);
        }
        let server = ServerAddress::parse(address)?;
        let key = AccessKey::parse(key).map_err(InvitationError::Key)?;
        Ok(Self { server, key })
    }

    /// An invitation to `server` with `key`.
    #[must_use]
    pub const fn new(server: ServerAddress, key: AccessKey) -> Self {
        Self { server, key }
    }

    /// The server's address.
    #[must_use]
    pub const fn server(&self) -> &ServerAddress {
        &self.server
    }

    /// The access key.
    #[must_use]
    pub const fn key(&self) -> &AccessKey {
        &self.key
    }
}

/// `authority` split into its host and its port, if any; `None` for a user name, a path, a query
/// or a fragment, which an invitation never has before its `#`.
fn split_port(authority: &str) -> Option<(&str, Option<&str>)> {
    if authority.is_empty() || authority.contains(['@', '/', '?', '#', '\\']) {
        return None;
    }
    if let Some(rest) = authority.strip_prefix('[') {
        let (inside, after) = rest.split_once(']')?;
        let host = &authority[..inside.len() + 2];
        return match after {
            "" => Some((host, None)),
            port => Some((host, Some(port.strip_prefix(':')?))),
        };
    }
    match authority.split_once(':') {
        Some((host, port)) => Some((host, Some(port))),
        None => Some((authority, None)),
    }
}

/// Whether `host` is a host name (letters, digits and dashes in dot-separated labels) or an IPv4
/// address; of IPv6 addresses, only this computer's.
fn is_host(host: &str) -> bool {
    if host == "[::1]" {
        return true;
    }
    if host.is_empty() || host.len() > 253 {
        return false;
    }
    host.split('.').all(|label| {
        !label.is_empty()
            && label.len() <= 63
            && !label.starts_with('-')
            && !label.ends_with('-')
            && label
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-')
    })
}

/// Whether `port` is a port number, 1 to 65535.
fn is_port(port: &str) -> bool {
    !port.is_empty()
        && port.bytes().all(|byte| byte.is_ascii_digit())
        && port.parse::<u16>().is_ok_and(|port| port > 0)
}

/// Whether `host` is this computer.
fn is_loopback(host: &str) -> bool {
    matches!(host, "localhost" | "127.0.0.1" | "[::1]")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key() -> String {
        AccessKey::from_values(core::array::from_fn(|index| u8::try_from(index).unwrap()))
            .unwrap()
            .header_value()
    }

    #[test]
    fn reads_the_invitation_the_product_owner_prints() {
        let line = format!("https://ballaconme.203-0-113-7.sslip.io/#{}", key());
        let invitation = ServerInvitation::parse(&line).unwrap();
        assert_eq!(
            invitation.server().host(),
            "ballaconme.203-0-113-7.sslip.io"
        );
        assert_eq!(
            invitation.server().base_url(),
            "https://ballaconme.203-0-113-7.sslip.io"
        );
        assert_eq!(invitation.key().header_value(), key());
    }

    #[test]
    fn reads_an_invitation_pasted_with_spaces_and_another_case() {
        let line = format!(
            "  HTTPS://Ballaconme.Example.ORG:8443#{}  \n",
            key().to_lowercase()
        );
        let invitation = ServerInvitation::parse(&line).unwrap();
        assert_eq!(invitation.server().host(), "ballaconme.example.org:8443");
        assert_eq!(invitation.key().header_value(), key());
        assert_eq!(
            invitation.server().to_string(),
            "https://ballaconme.example.org:8443"
        );
    }

    #[test]
    fn allows_plain_http_for_this_computer_only() {
        for host in ["127.0.0.1:8080", "localhost:1", "[::1]:65535", "[::1]"] {
            let line = format!("http://{host}/#{}", key());
            let invitation = ServerInvitation::parse(&line).unwrap();
            assert_eq!(invitation.server().base_url(), format!("http://{host}"));
        }
        for host in ["ballaconme.example.org", "10.0.0.1", "127.0.0.2"] {
            let line = format!("http://{host}/#{}", key());
            assert_eq!(
                ServerInvitation::parse(&line),
                Err(InvitationError::NotAnAddress),
                "{host}"
            );
        }
    }

    #[test]
    fn tells_a_line_without_a_key() {
        assert_eq!(
            ServerInvitation::parse("https://ballaconme.example.org/"),
            Err(InvitationError::NoKey)
        );
        assert_eq!(
            ServerInvitation::parse("https://ballaconme.example.org/#   "),
            Err(InvitationError::NoKey)
        );
        assert_eq!(ServerInvitation::parse(""), Err(InvitationError::NoKey));
    }

    #[test]
    fn tells_a_key_that_is_incomplete_or_mistyped() {
        let full = key();
        let short = format!("https://ballaconme.example.org/#{}", &full[..10]);
        assert_eq!(
            ServerInvitation::parse(&short),
            Err(InvitationError::Key(AccessKeyError::Incomplete))
        );
        let mut swapped: Vec<char> = full.chars().collect();
        swapped.swap(5, 6);
        let swapped: String = swapped.into_iter().collect();
        let line = format!("https://ballaconme.example.org/#{swapped}");
        assert_eq!(
            ServerInvitation::parse(&line),
            Err(InvitationError::Key(AccessKeyError::Mistyped))
        );
    }

    #[test]
    fn refuses_whatever_is_not_the_address_of_a_server() {
        let key = key();
        for address in [
            "ballaconme.example.org",
            "ftp://ballaconme.example.org",
            "https://",
            "https://ballaconme.example.org/v1",
            "https://ballaconme.example.org/?x=1",
            "https://teacher@ballaconme.example.org",
            "https://ballaconme..example.org",
            "https://-ballaconme.example.org",
            "https://ballaconme_example.org",
            "https://ballaconme.example.org:0",
            "https://ballaconme.example.org:99999",
            "https://ballaconme.example.org:",
            "https://ballaconme.example.org:80a",
            "https://[2001:db8::1]",
            "https://[::1]x",
            "https://ballaconme.example.org\\",
        ] {
            assert_eq!(
                ServerInvitation::parse(&format!("{address}#{key}")),
                Err(InvitationError::NotAnAddress),
                "{address}"
            );
        }
    }

    #[test]
    fn accepts_a_host_name_of_the_longest_label() {
        let label = "a".repeat(63);
        assert!(ServerAddress::parse(&format!("https://{label}.org")).is_ok());
        let too_long = "a".repeat(64);
        assert!(ServerAddress::parse(&format!("https://{too_long}.org")).is_err());
    }

    #[test]
    fn never_shows_the_key_in_debug_output() {
        let line = format!("https://ballaconme.example.org/#{}", key());
        let invitation = ServerInvitation::parse(&line).unwrap();
        let debug = format!("{invitation:?}");
        assert!(debug.contains("ballaconme.example.org"));
        assert!(!debug.contains(&key()[5..10]), "{debug}");
    }

    #[test]
    fn explains_each_failure() {
        assert_eq!(
            InvitationError::NotAnAddress.to_string(),
            "the invitation is not the address of a server"
        );
        assert_eq!(
            InvitationError::NoKey.to_string(),
            "the invitation holds no access key"
        );
        assert_eq!(
            InvitationError::Key(AccessKeyError::Incomplete).to_string(),
            "the access key is not complete"
        );
    }
}
