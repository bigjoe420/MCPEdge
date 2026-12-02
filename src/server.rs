//! The MCP server: four tools that expose live ESP32 telemetry to AI
//! coding agents over stdio.

use std::collections::HashSet;
use std::sync::Arc;

use rmcp::handler::server::wrapper::Parameters;
use rmcp::model::{CallToolResult, ContentBlock};
use rmcp::schemars::JsonSchema;
use rmcp::{ErrorData as McpError, ServerHandler, tool, tool_handler, tool_router};
use serde::Deserialize;
use tokio::sync::mpsc;

use crate::crash;
use crate::source::{SourceKind, TelemetryBuffer};

#[derive(Debug, Deserialize, JsonSchema)]
pub struct ReadTelemetryParams {
    /// Number of recent telemetry lines to return (default 50, max 500).
    #[schemars(description = "Number of recent telemetry lines to return")]
    pub lines: Option<u32>,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct SendCommandParams {
    /// The command string to send to the device, for example "restart".
    #[schemars(description = "Command string to send to the device")]
    pub command: String,
}

/// Shared server state. `Clone` so the `#[tool_router]` machinery can
/// hand a copy to each request.
#[derive(Clone)]
pub struct MCPEdgeServer {
    buffer: TelemetryBuffer,
    kind: Arc<SourceKind>,
    allow_write: bool,
    allowlist: Arc<HashSet<String>>,
    command_tx: Option<mpsc::Sender<String>>,
}

impl MCPEdgeServer {
    pub fn new(
        buffer: TelemetryBuffer,
        kind: SourceKind,
        allow_write: bool,
        allowlist: HashSet<String>,
        command_tx: Option<mpsc::Sender<String>>,
    ) -> Self {
        Self {
            buffer,
            kind: Arc::new(kind),
            allow_write,
            allowlist: Arc::new(allowlist),
            command_tx,
        }
    }

    fn device_label(&self) -> String {
        match self.kind.as_ref() {
            SourceKind::Simulated => {
                "SIM-ESP32P4 (simulated replay, no hardware attached)".to_string()
            }
            SourceKind::Serial { path, baud } => format!("{path} @ {baud} baud"),
        }
    }
}

#[tool_router]
impl MCPEdgeServer {
    /// List the serial ports visible to the OS and mark the attached one.
    #[tool(description = "List the serial/UART devices this server can see")]
    async fn list_devices(&self) -> String {
        let mut out = String::from("devices:\n");
        match self.kind.as_ref() {
            SourceKind::Simulated => out.push_str(
                "  - SIM-ESP32P4 (simulated replay, no hardware attached)\n",
            ),
            SourceKind::Serial { path, baud } => {
                match tokio_serial::available_ports() {
                    Ok(ports) if ports.is_empty() => {
                        out.push_str("  (no serial ports visible to the OS)\n");
                    }
                    Ok(ports) => {
                        for p in ports {
                            let name = p.port_name;
                            let marker = if name.eq_ignore_ascii_case(path) {
                                format!("  <- attached at {baud} baud")
                            } else {
                                String::new()
                            };
                            out.push_str(&format!("  - {name}{marker}\n"));
                        }
                    }
                    Err(e) => out.push_str(&format!("  (enumeration failed: {e})\n")),
                }
            }
        }
        out.push_str(&format!(
            "write access: {}",
            if self.allow_write { "enabled" } else { "disabled (read-only)" }
        ));
        out
    }

    /// Return the most recent telemetry lines from the rolling window.
    #[tool(description = "Read the most recent telemetry lines from the device")]
    async fn read_telemetry(
        &self,
        Parameters(params): Parameters<ReadTelemetryParams>,
    ) -> String {
        let n = params.lines.unwrap_or(50).clamp(1, 500) as usize;
        let lines = self.buffer.tail(n);
        if lines.is_empty() {
            return "telemetry buffer is empty; the source may still be starting".to_string();
        }
        format!("{} lines from {}:\n{}", lines.len(), self.device_label(), lines.join("\n"))
    }

    /// Scan the telemetry window for the most recent panic or crash and
    /// summarize it.
    #[tool(description = "Analyze the most recent crash or panic in the telemetry window")]
    async fn analyze_crash(&self) -> String {
        let snapshot = self.buffer.snapshot();
        match crash::analyze(&snapshot) {
            Some(report) => report.to_text(),
            None => "no crash or panic found in the current telemetry window".to_string(),
        }
    }

    /// Send a command to the device. Gated by `--allow-write` plus the
    /// command allowlist; rejected commands are reported as tool-level
    /// errors so the agent sees the reason.
    #[tool(description = "Send a command to the device (requires --allow-write and an allowlist match)")]
    async fn send_command(
        &self,
        Parameters(params): Parameters<SendCommandParams>,
    ) -> Result<CallToolResult, McpError> {
        let command = params.command.trim().to_string();
        if command.is_empty() {
            return Err(McpError::invalid_params("command must not be empty", None));
        }
        if !self.allow_write {
            return Ok(CallToolResult::error(vec![ContentBlock::text(
                "send_command is disabled: start mcpedge with --allow-write to enable writes",
            )]));
        }
        if !self.allowlist.contains(&command) {
            return Ok(CallToolResult::error(vec![ContentBlock::text(format!(
                "command '{command}' is not on the allowlist ({} entries); \
                 extend --allowlist or MCPEDGE_ALLOWLIST to permit it",
                self.allowlist.len()
            ))]));
        }
        let Some(tx) = &self.command_tx else {
            return Ok(CallToolResult::error(vec![ContentBlock::text(
                "no command channel is open for this source",
            )]));
        };
        match tx.send(command.clone()).await {
            Ok(()) => Ok(CallToolResult::success(vec![ContentBlock::text(format!(
                "command '{command}' sent to {}",
                self.device_label()
            ))])),
            Err(_) => Ok(CallToolResult::error(vec![ContentBlock::text(
                "command channel closed; the source task is not running",
            )])),
        }
    }
}

#[tool_handler(
    name = "mcpedge",
    version = "0.1.0",
    instructions = "MCPEdge bridges live ESP32 USB serial telemetry into your \
                    agent. Use list_devices to see what is attached, \
                    read_telemetry to pull recent lines, analyze_crash to \
                    summarize a panic, and send_command only when you are \
                    sure the command is on the allowlist."
)]
impl ServerHandler for MCPEdgeServer {}
