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

## Quickstart

No toolchain, no compile, no hardware. Download a binary, run it.

**1. Download the binary** from the
[latest release](https://github.com/bigjoe420/MCPEdge/releases/latest):
`mcpedge-vX.Y.Z-x86_64-pc-windows-msvc.zip` on Windows, the
`...-unknown-linux-gnu.tar.gz` on Linux. Extract it anywhere.

Windows will show a blue "Windows protected your PC" banner the first
time you run the .exe, because the binary is not code-signed. Click
**More info** → **Run anyway**. This is expected for small open-source
projects; the source this binary was built from is public in this repo.

Open a terminal in the folder where you extracted it. The easy way on
Windows: open that folder in File Explorer, click the address bar, type
`cmd`, press Enter. A terminal opens already sitting in the right
folder.

**2. See it working** (no hardware, no client, nothing to install):

```bash
mcpedge.exe --demo
```

(Leave off `.exe` on Linux.) Your terminal streams the recorded
ESP32-P4 telemetry: temperature and power readings, an I2C disconnect
warning, then a full Guru Meditation panic with a task watchdog
backtrace, looping until you press Ctrl+C.

**3. Run it as a server** so an AI agent can use it:

```bash
mcpedge.exe --simulate
```

It goes quiet: that silence is the server waiting for an MCP client. It
is not frozen. Any MCP client can now call:
- `list_devices` - what this server is attached to
- `read_telemetry` - the most recent lines from the rolling window
- `analyze_crash` - a structured summary of the latest panic
- `send_command` - write a command, gated by `--allow-write` and an allowlist

To poke it from the command line yourself, the MCP Inspector (this one
step needs Node.js):

```bash
npx @modelcontextprotocol/inspector mcpedge.exe -- --simulate
```

**Rather have a window than a terminal?** The same release page has the
**MCPEdge Inspector** installer (Windows `.exe`): a desktop app that
streams the telemetry, analyzes crashes, and sends allowlisted
commands, no terminal and no Node.js. Install it like any Windows app,
then run `MCPEdge Inspector` from the Start menu. It defaults to
simulation mode; real hardware is under Settings or the same flags as
the server.

## Building from source

You need a Rust toolchain (1.88 or newer). Developers who want to hack
on the code, this is your path; everyone else should use the binary
above.

**1. Install Rust** (skip if `cargo --version` already works in your
terminal).

Windows:

- Download `rustup-init.exe` from [win.rustup.rs](https://win.rustup.rs/x86_64)
  and run it. Press Enter when it asks to choose an install option
  (the default is correct).
- If it stops with an error about the Microsoft C++ Build Tools, install
  them first: get [Visual Studio Build Tools](https://visualstudio.microsoft.com/visual-cpp-build-tools/),
  choose the **Desktop development with C++** workload (the download is
  free), then run `rustup-init.exe` again.

Ubuntu / other Linux:

```bash
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh
```

Then open a **new** terminal (the installer only updates the PATH there)
and confirm:

```bash
cargo --version
```

You want it to print `1.88` or newer. If the command is not found, close
and reopen the terminal once more.

**2. Get the code.** Easiest way, no git required:

- On this repo's page, click the green **Code** button → **Download ZIP**.
- Open the ZIP and **Extract All** to somewhere simple, like
  `C:\MCPEdge-main` (Windows) or your home folder (Linux). The extracted
  folder is named `MCPEdge-main`.
- In the terminal, go into that folder:

```bash
cd C:\MCPEdge-main
```

(If you already have git and prefer it: `git clone https://github.com/bigjoe420/MCPEdge.git` gives you a `MCPEdge` folder instead; `cd MCPEdge`.)

**3. Run it:**

```bash
cargo run -- --simulate
```

The first run takes a few minutes: cargo downloads the dependencies
and compiles them. Later runs start in seconds. When it finishes
compiling, the server sits quietly waiting for an MCP client; that
silence is normal, it is not frozen.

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

## Inspector UI

If you want a window instead of wiring the server into an agent right
away, there is a desktop inspector (Tauri v2) that wraps the same four
tools. **Users:** install it from the
[latest release](https://github.com/bigjoe420/MCPEdge/releases/latest)
(Windows `.exe`, like any app) and run MCPEdge Inspector from the Start
menu. **Developers building from source:**

```bash
cd src-tauri
cargo run
```

It defaults to simulation mode; pass the same flags as the headless
server, for example `cargo run -- --port COM5 --allow-write --allowlist
restart,status`. The window streams the rolling telemetry buffer live,
and the right column runs `analyze_crash` on demand and sends
allowlisted commands. Screenshots below are from the simulated target,
no hardware attached.

## Screenshots

![Live telemetry from the simulated ESP32-P4 target](docs/screenshots/inspector-live.png)

The inspector in simulation mode. The left pane streams the rolling
telemetry window exactly as the MCP server sees it: power and sensor
readings at the top, then a full Guru Meditation panic with the task
watchdog backtrace (the red line), the register dump, and the reboot
sequence. No serial monitor, no copy-paste: this is the same buffer
`read_telemetry` serves to an agent.

![Crash analysis rendered from the telemetry window](docs/screenshots/inspector-crash.png)

Pressing `analyze_crash` scans the window for ESP-IDF panic markers and
renders the structured result: exception `StoreProhibited`, faulting
address, PC, the watchdog task that tripped, reset reason, and the raw
backtrace. On real hardware this turns a wall of panic text into the
half-dozen fields that actually matter, both for you and for the agent
holding the context window.

## Docs

- `docs/ARCHITECTURE.md` - module map and design decisions
- `DX-NOTES.md` - friction log from the build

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
