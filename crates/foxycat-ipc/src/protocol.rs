//! IPC protocol v1 message types (`SPEC-COMMON-001` FR-COMMON-010..014).
//!
//! Wire format is JSON tagged with `"type"` (snake_case). Unknown JSON fields
//! are ignored. Unknown server event types, client message types, and command
//! types are preserved in `Unknown(Value)` variants so peers can ignore or
//! report them without failing to decode the enclosing frame.

use serde::{Deserialize, Deserializer, Serialize, Serializer};
use serde_json::Value;

/// Current IPC protocol version (`hello`/`welcome` must carry equal versions).
pub const PROTOCOL_VERSION: u32 = 1;

/// Error code strings used in response/error messages.
pub mod error_codes {
    pub const UNKNOWN_COMMAND: &str = "unknown_command";
    pub const INVALID_ID: &str = "invalid_id";
    pub const INTERNAL_ERROR: &str = "internal_error";
    pub const HANDSHAKE_REQUIRED: &str = "handshake_required";
    pub const VERSION_MISMATCH: &str = "version_mismatch";
    pub const INVALID_MESSAGE: &str = "invalid_message";
    pub const FRAME_TOO_LARGE: &str = "frame_too_large";
    pub const HANDSHAKE_TIMEOUT: &str = "handshake_timeout";
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct WorkspaceInfo {
    pub id: u64,
    pub name: String,
    pub active: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct OutputInfo {
    pub id: u64,
    pub name: String,
    pub primary: bool,
    pub logical_width: u32,
    pub logical_height: u32,
    pub scale: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ToplevelInfo {
    pub id: u64,
    pub app_id: String,
    pub title: String,
    pub workspace_id: Option<u64>,
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Snapshot {
    pub workspaces: Vec<WorkspaceInfo>,
    pub outputs: Vec<OutputInfo>,
    pub toplevels: Vec<ToplevelInfo>,
    pub focused_toplevel: Option<u64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ResponseError {
    pub code: String,
    pub message: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Response {
    pub request_id: u64,
    pub ok: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<ResponseError>,
}

impl Response {
    pub fn ok(request_id: u64) -> Self {
        Self {
            request_id,
            ok: true,
            error: None,
        }
    }

    pub fn error(request_id: u64, code: impl Into<String>, message: impl Into<String>) -> Self {
        Self {
            request_id,
            ok: false,
            error: Some(ResponseError {
                code: code.into(),
                message: message.into(),
            }),
        }
    }
}

// ---------------------------------------------------------------------------
// Command
// ---------------------------------------------------------------------------

/// A client-to-server command. Unknown command types decode to
/// [`Command::Unknown`] so servers can reply `unknown_command` without closing
/// the connection (FR-COMMON-012).
#[derive(Debug, Clone, PartialEq)]
pub enum Command {
    ActivateWorkspace { workspace_id: u64 },
    FocusToplevel { toplevel_id: u64 },
    CloseToplevel { toplevel_id: u64 },
    Unknown(Value),
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
enum KnownCommand {
    ActivateWorkspace { workspace_id: u64 },
    FocusToplevel { toplevel_id: u64 },
    CloseToplevel { toplevel_id: u64 },
}

impl From<KnownCommand> for Command {
    fn from(value: KnownCommand) -> Self {
        match value {
            KnownCommand::ActivateWorkspace { workspace_id } => {
                Command::ActivateWorkspace { workspace_id }
            }
            KnownCommand::FocusToplevel { toplevel_id } => Command::FocusToplevel { toplevel_id },
            KnownCommand::CloseToplevel { toplevel_id } => Command::CloseToplevel { toplevel_id },
        }
    }
}

impl Serialize for Command {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        match self {
            Command::ActivateWorkspace { workspace_id } => KnownCommand::ActivateWorkspace {
                workspace_id: *workspace_id,
            },
            Command::FocusToplevel { toplevel_id } => KnownCommand::FocusToplevel {
                toplevel_id: *toplevel_id,
            },
            Command::CloseToplevel { toplevel_id } => KnownCommand::CloseToplevel {
                toplevel_id: *toplevel_id,
            },
            Command::Unknown(value) => return value.serialize(serializer),
        }
        .serialize(serializer)
    }
}

impl<'de> Deserialize<'de> for Command {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let value = Value::deserialize(deserializer)?;
        match value.get("type").and_then(Value::as_str) {
            Some("activate_workspace" | "focus_toplevel" | "close_toplevel") => {
                serde_json::from_value::<KnownCommand>(value)
                    .map(Command::from)
                    .map_err(serde::de::Error::custom)
            }
            _ => Ok(Command::Unknown(value)),
        }
    }
}

// ---------------------------------------------------------------------------
// Client -> server messages
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq)]
pub enum ClientMessage {
    Hello {
        protocol_version: u32,
        client: String,
        client_version: String,
    },
    Request {
        request_id: u64,
        command: Command,
    },
    Unknown(Value),
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
enum KnownClientMessage {
    Hello {
        protocol_version: u32,
        client: String,
        client_version: String,
    },
    Request {
        request_id: u64,
        command: Command,
    },
}

impl Serialize for ClientMessage {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        match self {
            ClientMessage::Hello {
                protocol_version,
                client,
                client_version,
            } => KnownClientMessage::Hello {
                protocol_version: *protocol_version,
                client: client.clone(),
                client_version: client_version.clone(),
            }
            .serialize(serializer),
            ClientMessage::Request {
                request_id,
                command,
            } => KnownClientMessage::Request {
                request_id: *request_id,
                command: command.clone(),
            }
            .serialize(serializer),
            ClientMessage::Unknown(value) => value.serialize(serializer),
        }
    }
}

impl<'de> Deserialize<'de> for ClientMessage {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let value = Value::deserialize(deserializer)?;
        match value.get("type").and_then(Value::as_str) {
            Some("hello") => {
                let KnownClientMessage::Hello {
                    protocol_version,
                    client,
                    client_version,
                } = serde_json::from_value::<KnownClientMessage>(value)
                    .map_err(serde::de::Error::custom)?
                else {
                    unreachable!("tag checked above");
                };
                Ok(ClientMessage::Hello {
                    protocol_version,
                    client,
                    client_version,
                })
            }
            Some("request") => {
                let KnownClientMessage::Request {
                    request_id,
                    command,
                } = serde_json::from_value::<KnownClientMessage>(value)
                    .map_err(serde::de::Error::custom)?
                else {
                    unreachable!("tag checked above");
                };
                Ok(ClientMessage::Request {
                    request_id,
                    command,
                })
            }
            _ => Ok(ClientMessage::Unknown(value)),
        }
    }
}

// ---------------------------------------------------------------------------
// Server -> client messages
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq)]
pub enum ServerMessage {
    Welcome {
        protocol_version: u32,
        server_version: String,
    },
    Snapshot(Snapshot),
    WorkspaceUpdated {
        workspace: WorkspaceInfo,
    },
    WorkspaceRemoved {
        id: u64,
    },
    OutputUpdated {
        output: OutputInfo,
    },
    OutputRemoved {
        id: u64,
    },
    ToplevelUpdated {
        toplevel: ToplevelInfo,
    },
    ToplevelRemoved {
        id: u64,
    },
    FocusChanged {
        toplevel_id: Option<u64>,
    },
    WindowSwitcherUpdated {
        active: bool,
        selected_toplevel: Option<u64>,
        toplevels: Vec<ToplevelInfo>,
    },
    Response(Response),
    Error {
        code: String,
        message: String,
    },
    /// Unknown event/message type ignored by forward-compatible clients.
    Unknown(Value),
}

impl ServerMessage {
    pub fn error(code: impl Into<String>, message: impl Into<String>) -> Self {
        Self::Error {
            code: code.into(),
            message: message.into(),
        }
    }
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
enum KnownServerMessage {
    Welcome {
        protocol_version: u32,
        server_version: String,
    },
    Snapshot {
        workspaces: Vec<WorkspaceInfo>,
        outputs: Vec<OutputInfo>,
        toplevels: Vec<ToplevelInfo>,
        focused_toplevel: Option<u64>,
    },
    WorkspaceUpdated {
        workspace: WorkspaceInfo,
    },
    WorkspaceRemoved {
        id: u64,
    },
    OutputUpdated {
        output: OutputInfo,
    },
    OutputRemoved {
        id: u64,
    },
    ToplevelUpdated {
        toplevel: ToplevelInfo,
    },
    ToplevelRemoved {
        id: u64,
    },
    FocusChanged {
        toplevel_id: Option<u64>,
    },
    WindowSwitcherUpdated {
        active: bool,
        selected_toplevel: Option<u64>,
        toplevels: Vec<ToplevelInfo>,
    },
    Response {
        request_id: u64,
        ok: bool,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        error: Option<ResponseError>,
    },
    Error {
        code: String,
        message: String,
    },
}

impl From<KnownServerMessage> for ServerMessage {
    fn from(value: KnownServerMessage) -> Self {
        match value {
            KnownServerMessage::Welcome {
                protocol_version,
                server_version,
            } => ServerMessage::Welcome {
                protocol_version,
                server_version,
            },
            KnownServerMessage::Snapshot {
                workspaces,
                outputs,
                toplevels,
                focused_toplevel,
            } => ServerMessage::Snapshot(Snapshot {
                workspaces,
                outputs,
                toplevels,
                focused_toplevel,
            }),
            KnownServerMessage::WorkspaceUpdated { workspace } => {
                ServerMessage::WorkspaceUpdated { workspace }
            }
            KnownServerMessage::WorkspaceRemoved { id } => ServerMessage::WorkspaceRemoved { id },
            KnownServerMessage::OutputUpdated { output } => ServerMessage::OutputUpdated { output },
            KnownServerMessage::OutputRemoved { id } => ServerMessage::OutputRemoved { id },
            KnownServerMessage::ToplevelUpdated { toplevel } => {
                ServerMessage::ToplevelUpdated { toplevel }
            }
            KnownServerMessage::ToplevelRemoved { id } => ServerMessage::ToplevelRemoved { id },
            KnownServerMessage::FocusChanged { toplevel_id } => {
                ServerMessage::FocusChanged { toplevel_id }
            }
            KnownServerMessage::WindowSwitcherUpdated {
                active,
                selected_toplevel,
                toplevels,
            } => ServerMessage::WindowSwitcherUpdated {
                active,
                selected_toplevel,
                toplevels,
            },
            KnownServerMessage::Response {
                request_id,
                ok,
                error,
            } => ServerMessage::Response(Response {
                request_id,
                ok,
                error,
            }),
            KnownServerMessage::Error { code, message } => ServerMessage::Error { code, message },
        }
    }
}

impl Serialize for ServerMessage {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        match self {
            ServerMessage::Welcome {
                protocol_version,
                server_version,
            } => KnownServerMessage::Welcome {
                protocol_version: *protocol_version,
                server_version: server_version.clone(),
            }
            .serialize(serializer),
            ServerMessage::Snapshot(snapshot) => KnownServerMessage::Snapshot {
                workspaces: snapshot.workspaces.clone(),
                outputs: snapshot.outputs.clone(),
                toplevels: snapshot.toplevels.clone(),
                focused_toplevel: snapshot.focused_toplevel,
            }
            .serialize(serializer),
            ServerMessage::WorkspaceUpdated { workspace } => KnownServerMessage::WorkspaceUpdated {
                workspace: workspace.clone(),
            }
            .serialize(serializer),
            ServerMessage::WorkspaceRemoved { id } => {
                KnownServerMessage::WorkspaceRemoved { id: *id }.serialize(serializer)
            }
            ServerMessage::OutputUpdated { output } => KnownServerMessage::OutputUpdated {
                output: output.clone(),
            }
            .serialize(serializer),
            ServerMessage::OutputRemoved { id } => {
                KnownServerMessage::OutputRemoved { id: *id }.serialize(serializer)
            }
            ServerMessage::ToplevelUpdated { toplevel } => KnownServerMessage::ToplevelUpdated {
                toplevel: toplevel.clone(),
            }
            .serialize(serializer),
            ServerMessage::ToplevelRemoved { id } => {
                KnownServerMessage::ToplevelRemoved { id: *id }.serialize(serializer)
            }
            ServerMessage::FocusChanged { toplevel_id } => KnownServerMessage::FocusChanged {
                toplevel_id: *toplevel_id,
            }
            .serialize(serializer),
            ServerMessage::WindowSwitcherUpdated {
                active,
                selected_toplevel,
                toplevels,
            } => KnownServerMessage::WindowSwitcherUpdated {
                active: *active,
                selected_toplevel: *selected_toplevel,
                toplevels: toplevels.clone(),
            }
            .serialize(serializer),
            ServerMessage::Response(response) => KnownServerMessage::Response {
                request_id: response.request_id,
                ok: response.ok,
                error: response.error.clone(),
            }
            .serialize(serializer),
            ServerMessage::Error { code, message } => KnownServerMessage::Error {
                code: code.clone(),
                message: message.clone(),
            }
            .serialize(serializer),
            ServerMessage::Unknown(value) => value.serialize(serializer),
        }
    }
}

impl<'de> Deserialize<'de> for ServerMessage {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let value = Value::deserialize(deserializer)?;
        match value.get("type").and_then(Value::as_str) {
            Some(
                "welcome"
                | "snapshot"
                | "workspace_updated"
                | "workspace_removed"
                | "output_updated"
                | "output_removed"
                | "toplevel_updated"
                | "toplevel_removed"
                | "focus_changed"
                | "window_switcher_updated"
                | "response"
                | "error",
            ) => serde_json::from_value::<KnownServerMessage>(value)
                .map(ServerMessage::from)
                .map_err(serde::de::Error::custom),
            _ => Ok(ServerMessage::Unknown(value)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn wire_examples_match_spec() {
        let hello = ClientMessage::Hello {
            protocol_version: 1,
            client: "foxycat-shell".into(),
            client_version: "0.1.0".into(),
        };
        assert_eq!(
            serde_json::to_value(&hello).unwrap(),
            json!({
                "type": "hello",
                "protocol_version": 1,
                "client": "foxycat-shell",
                "client_version": "0.1.0"
            })
        );

        let request = ClientMessage::Request {
            request_id: 7,
            command: Command::ActivateWorkspace { workspace_id: 2 },
        };
        assert_eq!(
            serde_json::to_value(&request).unwrap(),
            json!({
                "type": "request",
                "request_id": 7,
                "command": {"type": "activate_workspace", "workspace_id": 2}
            })
        );

        let focus = ServerMessage::FocusChanged {
            toplevel_id: Some(11),
        };
        assert_eq!(
            serde_json::to_value(&focus).unwrap(),
            json!({"type": "focus_changed", "toplevel_id": 11})
        );

        let ok = ServerMessage::Response(Response::ok(7));
        assert_eq!(
            serde_json::to_value(&ok).unwrap(),
            json!({"type": "response", "request_id": 7, "ok": true})
        );

        let none = ServerMessage::FocusChanged { toplevel_id: None };
        assert_eq!(
            serde_json::to_value(&none).unwrap(),
            json!({"type": "focus_changed", "toplevel_id": null})
        );

        let switcher = ServerMessage::WindowSwitcherUpdated {
            active: true,
            selected_toplevel: Some(11),
            toplevels: vec![ToplevelInfo {
                id: 11,
                app_id: "google-chrome".into(),
                title: "Chrome".into(),
                workspace_id: Some(1),
            }],
        };
        let json = serde_json::to_value(&switcher).unwrap();
        assert_eq!(
            json,
            json!({
                "type": "window_switcher_updated",
                "active": true,
                "selected_toplevel": 11,
                "toplevels": [{
                    "id": 11,
                    "app_id": "google-chrome",
                    "title": "Chrome",
                    "workspace_id": 1
                }]
            })
        );
        assert_eq!(
            serde_json::from_value::<ServerMessage>(json).unwrap(),
            switcher
        );
    }

    #[test]
    fn unknown_fields_and_types_are_handled_forward_compatibly() {
        // Unknown extra fields are ignored on known messages.
        let snapshot: ServerMessage = serde_json::from_value(json!({
            "type": "snapshot",
            "workspaces": [],
            "outputs": [],
            "toplevels": [],
            "focused_toplevel": null,
            "future_field": {"anything": true}
        }))
        .unwrap();
        assert!(matches!(snapshot, ServerMessage::Snapshot(_)));

        // Unknown event types decode to Unknown and re-serialize unchanged.
        let event = json!({"type": "workspace_mood_changed", "id": 3});
        let msg: ServerMessage = serde_json::from_value(event.clone()).unwrap();
        assert_eq!(msg, ServerMessage::Unknown(event.clone()));
        assert_eq!(serde_json::to_value(&msg).unwrap(), event);

        // Unknown command types decode to Command::Unknown.
        let request: ClientMessage = serde_json::from_value(json!({
            "type": "request",
            "request_id": 9,
            "command": {"type": "warp_drive", "factor": 9}
        }))
        .unwrap();
        assert!(matches!(
            request,
            ClientMessage::Request {
                request_id: 9,
                command: Command::Unknown(_)
            }
        ));

        // Unknown client message types.
        let msg: ClientMessage = serde_json::from_value(json!({"type": "dance"})).unwrap();
        assert!(matches!(msg, ClientMessage::Unknown(_)));
    }

    #[test]
    fn supported_response_and_event_round_trips() {
        let messages = vec![
            ServerMessage::Welcome {
                protocol_version: PROTOCOL_VERSION,
                server_version: "0.1.0".into(),
            },
            ServerMessage::Snapshot(Snapshot {
                workspaces: vec![WorkspaceInfo {
                    id: 1,
                    name: "1".into(),
                    active: true,
                }],
                outputs: vec![OutputInfo {
                    id: 1,
                    name: "DP-1".into(),
                    primary: true,
                    logical_width: 1920,
                    logical_height: 1080,
                    scale: 1.0,
                }],
                toplevels: vec![ToplevelInfo {
                    id: 10,
                    app_id: "foxycat-terminal".into(),
                    title: "Terminal".into(),
                    workspace_id: Some(1),
                }],
                focused_toplevel: Some(10),
            }),
            ServerMessage::WorkspaceUpdated {
                workspace: WorkspaceInfo {
                    id: 2,
                    name: "2".into(),
                    active: false,
                },
            },
            ServerMessage::WorkspaceRemoved { id: 2 },
            ServerMessage::OutputUpdated {
                output: OutputInfo {
                    id: 2,
                    name: "HDMI-A-1".into(),
                    primary: false,
                    logical_width: 2560,
                    logical_height: 1440,
                    scale: 1.5,
                },
            },
            ServerMessage::OutputRemoved { id: 2 },
            ServerMessage::ToplevelUpdated {
                toplevel: ToplevelInfo {
                    id: 11,
                    app_id: "foxycat-files".into(),
                    title: "Home".into(),
                    workspace_id: None,
                },
            },
            ServerMessage::ToplevelRemoved { id: 11 },
            ServerMessage::FocusChanged { toplevel_id: None },
            ServerMessage::WindowSwitcherUpdated {
                active: true,
                selected_toplevel: Some(10),
                toplevels: vec![ToplevelInfo {
                    id: 10,
                    app_id: "foxycat-terminal".into(),
                    title: "Terminal".into(),
                    workspace_id: Some(1),
                }],
            },
            ServerMessage::WindowSwitcherUpdated {
                active: false,
                selected_toplevel: None,
                toplevels: Vec::new(),
            },
            ServerMessage::Response(Response::error(
                3,
                error_codes::INVALID_ID,
                "unknown workspace id 99",
            )),
            ServerMessage::Error {
                code: error_codes::VERSION_MISMATCH.into(),
                message: "expected 1".into(),
            },
        ];

        for message in messages {
            let value = serde_json::to_value(&message).unwrap();
            let decoded: ServerMessage = serde_json::from_value(value).unwrap();
            assert_eq!(decoded, message);
        }
    }
}
