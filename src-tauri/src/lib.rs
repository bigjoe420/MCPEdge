// Live inspector UI for MCPEdge. Reuses the library crate: one source
// task feeds the shared TelemetryBuffer, and the Tauri commands read it.
// Startup args mirror the headless server: --simulate (default),
// --port <path>, --baud <n>, --allow-write, --allowlist <csv>.

use std::collections::HashSet;
use std::sync::Arc;

use mcpedge::{SourceKind, TelemetryBuffer, run_source};
use serde::Serialize;
use tauri::{Manager, State};
use tokio::sync::mpsc;

struct AppState {
    buffer: TelemetryBuffer,
    kind: Arc<SourceKind>,
    allow_write: bool,
    allowlist: Arc<HashSet<String>>,
    command_tx: Option<mpsc::Sender<String>>,
}

#[derive(Serialize)]
struct TelemetryView {
    device: String,
    mode: String,
    write: bool,
    lines: Vec<String>,
}

fn parse_cli() -> (SourceKind, bool, HashSet<String>) {
    let args: Vec<String> = std::env::args().collect();
    let mut port: Option<String> = None;
    let mut baud: u32 = 115200;
    let mut allow_write = false;
    let mut allowlist: HashSet<String> = HashSet::new();
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--port" => {
                i += 1;
                if let Some(v) = args.get(i) {
                    port = Some(v.clone());
                }
            }
            "--baud" => {
                i += 1;
                if let Some(v) = args.get(i).and_then(|b| b.parse().ok()) {
                    baud = v;
                }
            }
            "--allow-write" => allow_write = true,
            "--allowlist" => {
                i += 1;
                if let Some(csv) = args.get(i) {
                    allowlist = csv
                        .split(',')
                        .map(|s| s.trim().to_string())
                        .filter(|s| !s.is_empty())
                        .collect();
                }
            }
            _ => {}
        }
        i += 1;
    }
    let kind = match port {
        Some(path) => SourceKind::Serial { path, baud },
        None => SourceKind::Simulated,
    };
    (kind, allow_write, allowlist)
}

#[tauri::command]
fn telemetry(state: State<AppState>, lines: u32) -> TelemetryView {
    let n = lines.clamp(1, 500) as usize;
    let (device, mode) = match state.kind.as_ref() {
        SourceKind::Simulated => (
            "SIM-ESP32P4 (simulated replay)".to_string(),
            "simulate".to_string(),
        ),
        SourceKind::Serial { path, baud } => (path.clone(), format!("{baud} baud")),
    };
    TelemetryView {
        device,
        mode,
        write: state.allow_write,
        lines: state.buffer.tail(n),
    }
}

#[tauri::command]
fn crash_report(state: State<AppState>) -> String {
    match mcpedge::crash::analyze(&state.buffer.snapshot()) {
        Some(report) => report.to_text(),
        None => "no crash or panic found in the current telemetry window".to_string(),
    }
}

#[tauri::command]
async fn send(state: State<'_, AppState>, command: String) -> Result<String, String> {
    let command = command.trim().to_string();
    if command.is_empty() {
        return Err("command must not be empty".to_string());
    }
    if !state.allow_write {
        return Err("send_command is disabled: start the inspector with --allow-write".to_string());
    }
    if !state.allowlist.contains(&command) {
        return Err(format!(
            "command '{command}' is not on the allowlist ({} entries)",
            state.allowlist.len()
        ));
    }
    let Some(tx) = &state.command_tx else {
        return Err("no command channel is open".to_string());
    };
    tx.send(command.clone())
        .await
        .map_err(|_| "command channel closed".to_string())?;
    Ok(format!("command '{command}' sent"))
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let (kind, allow_write, allowlist) = parse_cli();
    let kind = Arc::new(kind);
    let buffer = TelemetryBuffer::default();
    let (command_tx, command_rx) = mpsc::channel::<String>(16);
    let (command_tx, command_rx) = if allow_write {
        (Some(command_tx), Some(command_rx))
    } else {
        (None, None)
    };

    let state_buffer = buffer.clone();
    let setup_kind = kind.clone();
    tauri::Builder::default()
        .setup(move |app| {
            // LESSONS L16: spawn through tauri::async_runtime, never
            // tokio::spawn inside constructors. run_source only returns
            // a future, so it is safe to spawn here.
            tauri::async_runtime::spawn(run_source(
                setup_kind.as_ref().clone(),
                buffer,
                command_rx,
            ));
            // WebView2 on this host rasterizes ~15% above unit zoom
            // (verified empirically: elements render past the client
            // edge while innerWidth equals the window size). Pin the
            // zoom factor so the layout matches the window.
            if let Some(window) = app.handle().get_webview_window("main") {
                let _ = window.set_zoom(1.0);
            }
            let _ = app;
            Ok(())
        })
        .manage(AppState {
            buffer: state_buffer,
            kind,
            allow_write,
            allowlist: Arc::new(allowlist),
            command_tx,
        })
        .invoke_handler(tauri::generate_handler![telemetry, crash_report, send])
        .run(tauri::generate_context!())
        .expect("error while running MCPEdge Inspector");
}
