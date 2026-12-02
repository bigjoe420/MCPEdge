# Architecture

MCPEdge is one binary with four modules.

## Module map

- `src/main.rs` - CLI parsing (`--simulate`, `--port`, `--baud`,
  `--allow-write`, `--allowlist`), environment fallbacks, and the
  composition root. Spawns the source task, then serves MCP over stdio.
- `src/source.rs` - telemetry sources. `SourceKind::Simulated` replays
  recorded fixtures on a timer. `SourceKind::Serial` owns the UART:
  it reads lines, pushes them into the buffer, and reconnects with
  backoff after a disconnect. Accepted commands flow back down the same
  task through an mpsc channel, so there is one owner of the port.
- `src/server.rs` - the four MCP tools and their gating rules.
- `src/crash.rs` - the ESP-IDF panic parser. Pure functions over a
  string, fully unit tested against a recorded Guru Meditation dump.

## Data flow

```
UART (or simulator) -> source task -> TelemetryBuffer (4096 lines)
                                          |
                                    MCP tool handlers (stdio)
```

The buffer is the single shared state. Tool handlers never touch the
serial port, which keeps locking simple: one `Mutex<VecDeque<String>>`
behind an Arc, poison-tolerant because a poisoned guard still holds
valid data.

## Decisions worth knowing

**One owner of the port.** The serial port is opened, read, and written
from a single task. `send_command` ships strings over an mpsc channel
rather than cloning the port handle, because split read/write halves of
a `SerialStream` are simpler to reason about than `try_clone` semantics
on Windows.

**Writes are double-gated.** `send_command` requires `--allow-write`
(which opens the command channel at all) plus an exact match against
the allowlist. An agent that hallucinates a dangerous command hits the
second gate. Rejections are tool-level errors, so the agent sees the
reason in the result rather than an opaque protocol failure.

**Simulation replays a crash on purpose.** The simulator injects the
recorded Guru Meditation dump once per cycle, so `analyze_crash` always
has material even in the first minute of a demo.

**The crash parser tolerates truncation.** A serial window cut
mid-dump still yields whatever fields were captured; every field in
`CrashReport` is optional.

## Known limits

- Line framing assumes UTF-8 text output from the firmware, which
  covers ESP-IDF `esp_log` output. Binary protocols are out of scope.
- A live crash capture through `analyze_crash` is verified against the
  recorded fixture but not yet against a physical panic; the parser
  fields are pinned by unit tests either way.
- The mid-session cable-pull reconnect path is implemented (2 s retry
  loop) and the missing-port path is verified, but an unplug-and-replug
  with a live device has not been exercised.
