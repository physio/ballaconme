//! The colleagues' server, as the game menu's dialog shows and changes it (ADR 0033). The access
//! key only ever goes from the UI to the engine, pasted with the invitation: no answer and no
//! event carries it back.

use core::fmt;

use serde::{Deserialize, Serialize};
use sharing::{Connection, ServerHealth};

/// How the colleagues' server fared lately.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ServerStatusDto {
    /// Nothing failed lately: the next preparation asks it.
    Ready,
    /// It failed in the last 10 minutes: it is left alone until then, and preparations
    /// extract on this computer.
    Unreachable,
    /// It refused the access key: a new invitation is needed.
    KeyRefused,
}

impl From<ServerHealth> for ServerStatusDto {
    fn from(health: ServerHealth) -> Self {
        match health {
            ServerHealth::Ready => Self::Ready,
            ServerHealth::Unreachable => Self::Unreachable,
            ServerHealth::KeyRefused => Self::KeyRefused,
        }
    }
}

/// `get_colleagues_server`, `connect_colleagues_server`, `set_analysis_sharing`: the colleagues'
/// server of this computer. Never the access key.
///
/// On the wire: `{ "type": "notConnected" }` or `{ "type": "connected", "host": "…",
/// "label": "…", "sharing": true, "status": "ready" }`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(
    tag = "type",
    rename_all = "camelCase",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
pub enum ColleaguesServerDto {
    /// This computer has no colleagues' server: every analysis is extracted here.
    NotConnected,
    /// This computer uses a colleagues' server.
    Connected {
        /// The server's host name, with its port when it has one.
        host: String,
        /// The label the product owner gave the access key: who it was given to.
        label: String,
        /// Whether analysis sharing is on: the analyses extracted here are offered to the
        /// server.
        sharing: bool,
        /// How the server fared lately.
        status: ServerStatusDto,
    },
}

impl From<Option<Connection>> for ColleaguesServerDto {
    fn from(connection: Option<Connection>) -> Self {
        connection.map_or(Self::NotConnected, Self::from)
    }
}

impl From<Connection> for ColleaguesServerDto {
    fn from(connection: Connection) -> Self {
        Self::Connected {
            host: connection.host,
            label: connection.label,
            sharing: connection.sharing,
            status: connection.health.into(),
        }
    }
}

/// `connect_colleagues_server`: the invitation the teacher pasted, a line
/// `https://<server>/#<access key>`.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ConnectColleaguesServerRequest {
    /// The invitation, as pasted: spaces, case and dashes in the key do not matter.
    pub invitation: String,
}

impl fmt::Debug for ConnectColleaguesServerRequest {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        // The invitation holds the access key: never in a log.
        f.debug_struct("ConnectColleaguesServerRequest")
            .finish_non_exhaustive()
    }
}

/// `set_analysis_sharing`: turns analysis sharing on or off.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SetAnalysisSharingRequest {
    /// Whether the analyses extracted on this computer are offered to the colleagues' server.
    pub sharing: bool,
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn connection(health: ServerHealth) -> Connection {
        Connection {
            host: "ballaconme.example.org".into(),
            label: "MG – Liceo X".into(),
            sharing: true,
            health,
        }
    }

    #[test]
    fn tells_a_connected_server_without_its_key() {
        let wire = serde_json::to_value(ColleaguesServerDto::from(Some(connection(
            ServerHealth::Ready,
        ))))
        .unwrap();
        assert_eq!(
            wire,
            json!({
                "type": "connected",
                "host": "ballaconme.example.org",
                "label": "MG – Liceo X",
                "sharing": true,
                "status": "ready",
            })
        );
    }

    #[test]
    fn tells_no_server_by_its_type_only() {
        assert_eq!(
            serde_json::to_value(ColleaguesServerDto::from(None)).unwrap(),
            json!({ "type": "notConnected" })
        );
    }

    #[test]
    fn maps_every_health_of_the_server() {
        for (health, wire) in [
            (ServerHealth::Ready, "ready"),
            (ServerHealth::Unreachable, "unreachable"),
            (ServerHealth::KeyRefused, "keyRefused"),
        ] {
            assert_eq!(
                serde_json::to_value(ServerStatusDto::from(health)).unwrap(),
                json!(wire)
            );
        }
    }

    #[test]
    fn never_shows_the_invitation_in_debug_output() {
        let request = ConnectColleaguesServerRequest {
            invitation: "https://ballaconme.example.org/#BCM7-SECRET".into(),
        };
        assert!(!format!("{request:?}").contains("SECRET"));
    }

    #[test]
    fn refuses_a_request_without_its_field_or_with_another() {
        assert!(serde_json::from_value::<ConnectColleaguesServerRequest>(json!({})).is_err());
        assert!(
            serde_json::from_value::<SetAnalysisSharingRequest>(json!({ "sharing": "yes" }))
                .is_err()
        );
        assert!(
            serde_json::from_value::<SetAnalysisSharingRequest>(
                json!({ "sharing": true, "key": "x" })
            )
            .is_err()
        );
        assert_eq!(
            serde_json::from_value::<SetAnalysisSharingRequest>(json!({ "sharing": false }))
                .unwrap(),
            SetAnalysisSharingRequest { sharing: false }
        );
    }
}
