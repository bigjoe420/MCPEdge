# Contributing to MCPEdge

Thanks for helping. MCPEdge is a small, local-first project and we want
contributing to feel the same way: small, focused changes, verified
honestly.

## Getting set up (developers)

You need a Rust toolchain (1.88 or newer). See the "Building from
source" section of the README for the full install walkthrough,
including the Windows C++ Build Tools prerequisite.

```bash
git clone https://github.com/bigjoe420/MCPEdge.git
cd MCPEdge
cargo test            # everything must pass
cargo run -- --demo   # human-readable sanity check, no client needed
cargo run -- --simulate   # the MCP server path
python tools/mcp_smoke.py # end-to-end JSON-RPC check of all four tools
```

## Ground rules

- **Conventional commits** (`feat:`, `fix:`, `docs:`, `ci:`, `test:`).
  One logical change per commit.
- **Every commit passes the pre-commit gate:** review `git status` by
  file; scan the staged diff for secrets, personal paths (`C:\Users`),
  real names, and AI phrasing; strip EXIF from any committed image.
  Journals (`KIMI.md`, `ROADMAP.md`, `PROGRESS.md`) and `VIDEO-SCRIPT.md`
  are local-only and gitignored: never stage them.
- **No new dependency without a security pass:** what network access it
  adds, what it drags in. Prefer the standard library.
- **Public prose is human prose:** complete sentences, no em-dashes, no
  marketing voice. README and `docs/` are the only markdown that ships.
- **Simulation stays first-class:** any feature that touches the serial
  path must keep working with `--simulate` and `--demo`, because most
  contributors (and CI) have no hardware attached.
- **If you hit real friction, add it to `DX-NOTES.md` the same day**,
  with the fix. That file is the project's memory of what hurt.

## Where things live

- `src/main.rs` - CLI parsing and the composition root
- `src/source.rs` - telemetry sources (serial + simulation), the buffer
- `src/server.rs` - the four MCP tools and their gating rules
- `src/crash.rs` - the ESP-IDF panic parser (pure functions, unit tested)
- `src-tauri/` - the optional desktop inspector (Tauri v2)
- `ui/dist/` - the inspector frontend, embedded at compile time
- `tests/fixtures/` - recorded telemetry and a real Guru Meditation dump
- `tools/` - smoke test, soak test, screenshot capture

## Releasing

Maintainers only: annotated tags (`git tag -a vX.Y.Z`) trigger CI, which
builds the release binaries and the inspector installer and attaches
them to the GitHub Release. Verify new binaries on a fresh-VM snapshot,
never on the build machine (see `DX-NOTES.md`: the VCRUNTIME140 lesson).
