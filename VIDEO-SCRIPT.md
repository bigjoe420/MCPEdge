# VIDEO-SCRIPT.md : MCPEdge 4-5 Minute Walkthrough Script

> **SHIPPED DOCUMENT.** Part of the mandatory deliverable bundle
> (KIMI.md section 2A). Target: YouTube (@joekyser), 4 to 5 minutes
> total, high signal density. Written in plain, direct engineering
> language. No AI filler, no em-dashes, no hype. Assemble from the
> "Demo material" section of `PROGRESS.md`, never from memory.

---

## Timing budget

| Segment | Time | Goal |
|---------|------|------|
| A. The problem | 0:00-0:20 (20 s) | A developer feels the pain immediately |
| B. Architecture and code walkthrough | 0:20-2:00 | Show systems-level depth: structure, key modules, the interesting decision |
| C. Live demo | 2:00-4:20 | Run the real thing, including `--simulate` for reviewers without hardware |
| D. Takeaways | 4:20-4:50 | What was learned, what the viewer can reuse |

Keep 10 seconds of slack. If any segment runs long, cut scope, never
speed up the talking.

---

## A. The problem (0:00-0:20, one or two sentences on camera)

If you have done ESP32 bring-up with an AI agent writing the code, you
know the loop: flash, open a serial monitor, copy the panic by hand,
paste it back into the chat. MCPEdge closes that loop. Your agent reads
the board directly.

> Rough cut: flash, copy, paste, repeat. Every crash costs a context
> switch. What if the agent could just ask the board what happened?

---

## B. Architecture and code walkthrough (0:20-2:00)

MCPEdge is a Rust MCP server, about 600 lines. One task owns the serial
port and pushes decoded lines into a rolling 4096-line buffer. The four
MCP tools read from that buffer, so tool calls never touch the UART. A
crash analyzer scans the buffer for ESP-IDF panic markers and pulls out
the exception, the fault address, the register dump, and the backtrace.

Points that must land:
- The one interesting design decision: writes are double-gated.
  `send_command` needs `--allow-write` to open the command channel at
  all, then an exact allowlist match. An agent that hallucinates a
  dangerous command hits the second gate and the rejection comes back
  as a tool result it can actually read.
- Where the hard parts live: the crash parser in `src/crash.rs`
  (point at the EXCCAUSE table and the fixture-backed test) and the
  reconnect loop in `src/source.rs`, which keeps the server alive
  through a cable pull.
- One moment of developer empathy: the simulator replays a recorded
  Guru Meditation dump once per cycle on purpose, so `analyze_crash`
  always has material to show, even in the first minute of a demo with
  no hardware.

Shot list:
1. Repo file tree, zoom into src/server.rs tool definitions.
2. src/source.rs: the serial task and its reconnect loop.
3. src/crash.rs: the fixture test asserting EXCCAUSE 0x1d is
   StoreProhibited.

---

## C. Live demo (2:00-4:20)

1. Clone or clean checkout, run the quickstart exactly as written in
   the README. Time it. It must be under 2 minutes.
   (`cargo run -- --simulate`, then attach the MCP Inspector.)
2. Call `read_telemetry` and show live SHT31 temperature, power rail,
   and Wi-Fi RSSI lines streaming from the simulated ESP32-P4.
3. Call `analyze_crash` on the recorded Guru Meditation dump: exception
   StoreProhibited, core 0, EXCVADDR 0x0, watchdog on uart_rx_task, the
   7-frame backtrace, and the reset reason, all structured.
4. `--simulate` mode on a machine with no hardware or keys, exactly as
   a reviewer would experience it (this whole demo is that mode).
5. Call `send_command` with an allowlisted command and then with an
   off-allowlist one, and show the tool-level rejection the agent sees.

Demo moments sourced from PROGRESS.md "Demo material":
- analyze_crash dissects a Guru Meditation from simulated telemetry
  (2026-12-02).

---

## D. Takeaways (4:20-4:50)

Three things to steal. First, an MCP server over stdio is a thin layer
over a shared buffer; keep one task owning the hardware. Second, gate
agent writes twice: a flag to open the channel, an allowlist to use it.
Third, always ship a simulated replay of your hardware so reviewers can
run everything in two minutes. The friction log in DX-NOTES.md shows the
two rmcp and ESP32 gotchas that will bite you on day one.

End with where the code lives: github.com/bigjoe420/mcpedge

---

## Production notes

- Record the live demo first; if a take fails, diagnose why before
  re-recording, because a demo that only works on take 7 is a bug
  report.
- Keep terminal font large, no personal paths visible in prompts or
  tabs.
- Re-verify every command in this script against the shipped code the
  day of recording. Note: the serial-hardware segment is planned but
  the hardware path is not yet verified; re-check the README status
  section before recording.

*Last updated: 2026-12-02*
