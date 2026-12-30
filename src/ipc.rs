use serde::{Deserialize, Serialize};
use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::Path;
use std::sync::mpsc::Sender;
use std::thread;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "cmd", rename_all = "kebab-case")]
pub enum IpcCommand {
    Toggle { page: Option<usize> },
    Open { page: Option<usize> },
    Close,
    Status,
    SetGlass { tint: f32 },
    SetTheme { theme: String },
    SetPage { page: usize },
    Expand { target: Option<String> },
    Reload,
    Quit,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct IpcResponse {
    pub ok: bool,
    pub message: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub status: Option<StatusSnapshot>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StatusSnapshot {
    pub open: bool,
    pub page: usize,
    pub theme: String,
    pub liquid_glass_tint: f32,
    pub reduce_transparency: bool,
    pub brightness: f32,
    pub volume: f32,
    pub muted: bool,
    pub wifi: bool,
    pub bluetooth: bool,
    pub airplane: bool,
    pub hotspot: bool,
    pub battery: Option<f32>,
    pub focus: Option<String>,
}

pub enum IpcEvent {
    Command {
        cmd: IpcCommand,
        reply: std::sync::mpsc::Sender<IpcResponse>,
    },
}

/// Bind the Unix domain socket IPC listener and spawn a lightweight reader thread.
pub fn spawn_server(socket_path: &Path, tx: Sender<IpcEvent>) -> std::io::Result<()> {
    if socket_path.exists() {
        let _ = std::fs::remove_file(socket_path);
    }
    if let Some(parent) = socket_path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let listener = UnixListener::bind(socket_path)?;
    thread::Builder::new()
        .name("cc-ipc".into())
        .spawn(move || {
            for stream in listener.incoming() {
                let Ok(stream) = stream else { continue };
                let tx = tx.clone();
                thread::spawn(move || handle_client(stream, tx));
            }
        })?;
    Ok(())
}

fn handle_client(stream: UnixStream, tx: Sender<IpcEvent>) {
    let Ok(read_stream) = stream.try_clone() else {
        return;
    };
    let mut reader = BufReader::new(read_stream);
    let mut writer = stream;
    let mut line = String::new();
    if reader.read_line(&mut line).is_err() || line.trim().is_empty() {
        return;
    }

    let response = match serde_json::from_str::<IpcCommand>(line.trim()) {
        Ok(cmd) => {
            let (rtx, rrx) = std::sync::mpsc::channel();
            if tx.send(IpcEvent::Command { cmd, reply: rtx }).is_ok() {
                rrx.recv().unwrap_or(IpcResponse {
                    ok: false,
                    message: "daemon dropped reply".into(),
                    status: None,
                })
            } else {
                IpcResponse {
                    ok: false,
                    message: "daemon shutting down".into(),
                    status: None,
                }
            }
        }
        Err(e) => IpcResponse {
            ok: false,
            message: format!("invalid command: {e}"),
            status: None,
        },
    };

    if let Ok(json) = serde_json::to_string(&response) {
        let _ = writeln!(writer, "{json}");
        let _ = writer.flush();
    }
}

/// Send one IPC command to a running `control-center` daemon.
pub fn send_command(socket_path: &Path, cmd: &IpcCommand) -> Result<IpcResponse, String> {
    let mut stream = UnixStream::connect(socket_path)
        .map_err(|e| format!("Could not connect to {}: {e}", socket_path.display()))?;
    let payload = serde_json::to_string(cmd).map_err(|e| e.to_string())?;
    writeln!(stream, "{payload}").map_err(|e| e.to_string())?;
    stream.flush().map_err(|e| e.to_string())?;

    let mut line = String::new();
    BufReader::new(stream)
        .read_line(&mut line)
        .map_err(|e| e.to_string())?;
    serde_json::from_str(line.trim()).map_err(|e| e.to_string())
}
