//! MCPEdge: bridge live ESP32 USB serial telemetry into AI coding agents.
//!
//! Run with `--simulate` to replay recorded ESP32-P4 telemetry with no
//! hardware attached. Without `--simulate`, a serial port is required.

use std::collections::HashSet;

use anyhow::{Context, bail};
use mcpedge::{MCPEdgeServer, SourceKind, TelemetryBuffer, run_source};
use rmcp::ServiceExt;
use tokio::sync::mpsc;

const USAGE: &str = "\
MCPEdge: MCP server bridging ESP32 USB serial telemetry to AI agents

Usage:
  mcpedge --demo
  mcpedge --simulate [options]
  mcpedge --port COM3 [--baud 115200] [options]

Options:
  --demo            Watch the simulated telemetry in your terminal; no
                    client, no hardware. Ctrl+C to stop.
  --simulate        Replay recorded telemetry; no hardware required
  --port <path>     Serial port (Windows: COM3, Linux: /dev/ttyUSB0)
  --baud <rate>     Baud rate (default 115200)
  --allow-write     Enable the send_command tool (default: read-only)
  --allowlist <csv> Comma-separated commands send_command may send
  --help            Show this message

Environment (flags win): MCPEDGE_PORT, MCPEDGE_BAUD, MCPEDGE_ALLOWLIST";

struct Cli {
    demo: bool,
    simulate: bool,
    port: Option<String>,
    baud: u32,
    allow_write: bool,
    allowlist: HashSet<String>,
}

fn parse_cli() -> anyhow::Result<Cli> {
    let mut demo = false;
    let mut simulate = false;
    let mut port = std::env::var("MCPEDGE_PORT").ok();
    let mut baud = std::env::var("MCPEDGE_BAUD")
        .ok()
        .and_then(|b| b.parse().ok())
        .unwrap_or(115200);
    let mut allow_write = false;
    let mut allowlist: HashSet<String> = std::env::var("MCPEDGE_ALLOWLIST")
        .map(|csv| csv.split(',').map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).collect())
        .unwrap_or_default();

    let args: Vec<String> = std::env::args().skip(1).collect();
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--demo" => demo = true,
            "--simulate" => simulate = true,
            "--port" => {
                i += 1;
                port = Some(args.get(i).context("--port needs a value")?.clone());
            }
            "--baud" => {
                i += 1;
                baud = args
                    .get(i)
                    .context("--baud needs a value")?
                    .parse()
                    .context("--baud must be a number")?;
            }
            "--allow-write" => allow_write = true,
            "--allowlist" => {
                i += 1;
                let csv = args.get(i).context("--allowlist needs a value")?;
                allowlist = csv
                    .split(',')
                    .map(|s| s.trim().to_string())
                    .filter(|s| !s.is_empty())
                    .collect();
            }
            "--help" | "-h" => {
                println!("{USAGE}");
                std::process::exit(0);
            }
            other => bail!("unknown argument '{other}'\n\n{USAGE}"),
        }
        i += 1;
    }

    if !demo && !simulate && port.is_none() {
        bail!("no source configured: pass --demo, --simulate, or --port <path>\n\n{USAGE}");
    }
    Ok(Cli {
        demo,
        simulate,
        port,
        baud,
        allow_write,
        allowlist,
    })
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let cli = parse_cli()?;

    if cli.demo {
        return mcpedge::run_demo().await;
    }

    let kind = if cli.simulate {
        SourceKind::Simulated
    } else {
        SourceKind::Serial {
            path: cli.port.clone().expect("port checked above"),
            baud: cli.baud,
        }
    };

    let buffer = TelemetryBuffer::default();
    // The command channel exists only when writes are enabled.
    let (command_tx, command_rx) = mpsc::channel::<String>(16);
    let (command_tx, command_rx) = if cli.allow_write {
        (Some(command_tx), Some(command_rx))
    } else {
        (None, None)
    };

    tokio::spawn(run_source(kind.clone(), buffer.clone(), command_rx));

    let server = MCPEdgeServer::new(
        buffer,
        kind,
        cli.allow_write,
        cli.allowlist,
        command_tx,
    );

    let service = server.serve(rmcp::transport::stdio()).await?;
    service.waiting().await?;
    Ok(())
}
