use clap::{Parser, Subcommand };
use niri_ipc::WorkspaceReferenceArg;
use serde::{Deserialize, Serialize};
use std::io::Write;
use std::os::unix::net::UnixStream;

use std::path::PathBuf;

use crate::service_state::Mode;

pub fn miri_socket_path() -> PathBuf {
    let runtime_dir =
        std::env::var("XDG_RUNTIME_DIR").expect("XDG_RUNTIME_DIR not set. Are you running in a Wayland session?");
    PathBuf::from(runtime_dir).join("miri.sock")
}

#[derive(Debug, Serialize, Deserialize)]
pub struct IPCMessageContainer {
    pub version: String,
    pub message: IPCMessage,
}

#[derive(Debug, Serialize, Deserialize)]
pub enum IPCMessage {
    CliExecute(Command),
}

impl IPCMessageContainer {
    pub fn new(message: IPCMessage) -> Self {
        Self {
            version: "1.0".to_string(),
            message,
        }
    }
}

#[derive(Parser)]
pub struct Args {
    #[command(subcommand)]
    pub command: Command,
}

#[derive(Debug, Subcommand, Serialize, Deserialize)]
pub enum Command {
    Service {
        #[command(subcommand)]
        service_command: MiriServiceCommand,
    },
    Action {
        #[command(subcommand)]
        action: MiriAction,
    },
    Get {
        #[command(subcommand)]
        get: MiriGet,
    },
    Override {
        #[command(subcommand)]
        override_action: MiriOverride,
    },
}

#[derive(Debug, Clone, Subcommand, Serialize, Deserialize)]
pub enum MiriServiceCommand {
    Start,
}

#[derive(Debug, Clone, Subcommand, Serialize, Deserialize)]
pub enum MiriAction {
    CycleFocusedWorkspaceMode,
    SetFocusedWorkspaceMode { mode: Mode },
}

#[derive(Debug, Clone, Subcommand, Serialize, Deserialize)]
pub enum MiriOverride {
    MoveColumnLeft,
    MoveColumnRight,
    MoveColumnToFirst,
    MoveColumnToLast,
    MoveColumnToMonitorUp,
    MoveColumnToMonitorDown,
    MoveColumnToMonitorLeft,
    MoveColumnToMonitorRight,
    MoveColumnToWorkspaceUp,
    MoveColumnToWorkspaceDown,
    /// Workspace index or name, parsed like niri's own `move-column-to-workspace`
    MoveColumnToWorkspace {
        reference: WorkspaceReferenceArg,
    },
}

#[derive(Debug, Subcommand, Serialize, Deserialize)]
pub enum MiriGet {
    FocusedWorkspaceMode,
}

#[derive(Debug)]
pub enum MiriServiceError {
    ConnectionFailed(String),
    SerializationFailed,
    SendFailed(String),
}

pub fn send_command_to_miri_service(command: Command) -> Result<(), MiriServiceError> {
    let mut stream =
        UnixStream::connect(miri_socket_path()).map_err(|e| MiriServiceError::ConnectionFailed(e.to_string()))?;

    let container = IPCMessageContainer::new(IPCMessage::CliExecute(command));
    let json = serde_json::to_string(&container).map_err(|_| MiriServiceError::SerializationFailed)?;

    let json_with_newline = format!("{}\n", json);
    stream
        .write_all(json_with_newline.as_bytes())
        .map_err(|e| MiriServiceError::SendFailed(e.to_string()))?;

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse_move_column_to_workspace(reference: &str) -> WorkspaceReferenceArg {
        let args = Args::try_parse_from(["miri", "override", "move-column-to-workspace", reference])
            .expect("arguments should parse");
        match args.command {
            Command::Override {
                override_action: MiriOverride::MoveColumnToWorkspace { reference },
            } => reference,
            _ => panic!("parsed into the wrong command"),
        }
    }

    #[test]
    fn move_column_to_workspace_takes_an_index() {
        assert_eq!(parse_move_column_to_workspace("2"), WorkspaceReferenceArg::Index(2));
    }

    #[test]
    fn move_column_to_workspace_takes_a_name() {
        assert_eq!(
            parse_move_column_to_workspace("web"),
            WorkspaceReferenceArg::Name("web".to_string())
        );
    }

    #[test]
    fn move_column_to_workspace_rejects_an_out_of_range_index() {
        assert!(Args::try_parse_from(["miri", "override", "move-column-to-workspace", "256"]).is_err());
    }
}
