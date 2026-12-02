# MCPEdge

Bridge live ESP32 USB serial telemetry into AI coding agents over the
Model Context Protocol. MCPEdge is a local-first MCP server written in
Rust: point it at a UART, or run it with no hardware at all, and your
agent can read telemetry, catch physical disconnects, and diagnose
Guru Meditation crashes without copy-pasting from a serial monitor.

## Why

Hardware bring-up means living in a serial monitor. When an AI agent is
doing the coding, every "what does the board say now" round trip costs a
context switch and a manual copy-paste. MCPEdge removes that step: the
agent queries the board directly through four tools, and physical
disconnects show up as reconnect messages in the same telemetry window
instead of a dead terminal.

## Quickstart (under 2 minutes)

Requires a Rust toolchain (1.88 or newer). No hardware needed.

```bash
git clone https://github.com/bigjoe420/MCPEdge.git
cd mcpedge
cargo run -- --simulate
```

That starts the MCP server on stdio in simulation mode, replaying
recorded ESP32-P4 telemetry: temperature and power readings, an I2C
disconnect warning, and a full Guru Meditation panic with a task
watchdog backtrace. The first build downloads crates from crates.io;
on a machine with a warm cargo cache the whole flow from clone to a
responding server measured about 45 seconds, verified from a clean
clone. Any MCP client can now call:
- `list_devices` - what this server is attached to
- `read_telemetry` - the most recent lines from the rolling window
- `analyze_crash` - a structured summary of the latest panic
- `send_command` - write a command, gated by `--allow-write` and an allowlist

To try it from the command line with the MCP Inspector:

```bash
npx @modelcontextprotocol/inspector cargo run -- --simulate
```

## With real hardware

```bash
cargo run -- --port COM3 --baud 115200
```

Linux example: `--port /dev/ttyUSB0`. The server reconnects
automatically if the USB cable drops; reconnect attempts appear in the
telemetry window. Writes stay disabled unless you opt in:

```bash
cargo run -- --port COM3 --allow-write --allowlist restart,status
```

Only commands on the allowlist are sent to the device. Environment
variables `MCPEDGE_PORT`, `MCPEDGE_BAUD`, and `MCPEDGE_ALLOWLIST` work
as defaults; CLI flags win.

## Wiring it into an agent

MCPEdge speaks MCP over stdio. Example for Claude Desktop, add to
`claude_desktop_config.json`:

```json
{
  "mcpServers": {
    "mcpedge": {
      "command": "mcpedge",
      "args": ["--simulate"]
    }
  }
}
```

For real hardware use `"args": ["--port", "COM3"]` and point the command
at a release build.

## How it works

A source task (serial port or simulated replay) pushes decoded lines
into a rolling 4096-line buffer. The MCP tool handlers read from that
buffer, so reads never touch the UART directly. The crash analyzer
scans the buffer for ESP-IDF panic markers (Guru Meditation header,
EXCCAUSE, EXCVADDR, register dump, backtrace, reset reason) and renders
the fields it found. See `docs/ARCHITECTURE.md` for the module map.

## Docs

- `docs/ARCHITECTURE.md` - module map and design decisions
- `DX-NOTES.md` - friction log from the build
- `VIDEO-SCRIPT.md` - walkthrough script

## Status

Verified end to end on real hardware (2026-12-02): an ESP32-S3 on
COM5 running the KAST firmware streams `kast: alive` telemetry through
`read_telemetry`, `send_command` writes through the UART (allowlisted),
and `list_devices` enumerates and marks the attached port. The crash
analyzer is verified against the recorded Guru Meditation fixture; a
live crash capture is the one path still awaiting a firmware panic.

One behavior worth knowing: a firmware that logs on a slow cadence (the
KAST board prints every 10 seconds) leaves the buffer empty for the
first few seconds. An empty `read_telemetry` right after startup is
normal, not a fault.

Cable-pull resilience is verified on hardware (2026-12-02): unplugging
the USB cable mid-stream surfaces `serial disconnected, retrying` lines
in the telemetry window, and replugging captures the full firmware boot
log (touch init, LVGL, audio path, SD mount) without restarting the
server.
