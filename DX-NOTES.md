# DX-NOTES.md : MCPEdge Developer Experience & Friction Log

> **SHIPPED DOCUMENT.** This file is part of the mandatory deliverable
> bundle (KIMI.md section 2A). It is public proof of developer empathy:
> the honest record of what hurt during the build and exactly how it got
> fixed. Written in plain, direct engineering prose. No AI filler, no
> em-dashes, no marketing voice. Add an entry the day a friction event
> costs real time, not from memory later.

---

## 1. Entry format

```
### YYYY-MM-DD : friction title
- **Observed:** what actually happened, with the exact error text or behavior
- **Cost:** how long it burned, in minutes or hours
- **Root cause:** why the friction exists (bad docs, wrong default, OS quirk,
  protocol edge case)
- **Fix:** the exact command, config change, or code change that resolved it
- **Status:** open / fixed / upstream-bug-reported
```

Rules:
- One entry per friction event worth 15 minutes or more.
- Quote exact error strings. Reviewers search for those strings.
- If the fix came from a doc page, link the page and note what the doc
  got wrong or left out.
- If the friction is a product or SDK bug worth reporting upstream,
  note the report link under Status.

---

## 2. Friction Log (newest first)

### 2026-12-07 : CI-built Windows exe failed on factory Windows: VCRUNTIME140.dll not found
- **Observed:** The v0.3.0 release binary ran on every developer machine but popped "The code execution cannot proceed because VCRUNTIME140.dll was not found" on the fresh-VM walkthrough the owner was recording.
- **Cost:** one broken release (v0.3.0) and a re-tag; the fix itself was minutes.
- **Root cause:** The MSVC toolchain dynamically links the C runtime by default. Every machine with Visual Studio, Build Tools, or common games already has the runtime DLLs, so local "it works on my box" verification structurally cannot catch this. Only a factory-Windows test can.
- **Fix:** Build the Windows release with `RUSTFLAGS: -C target-feature=+crt-static` so the runtime is embedded and the .exe is self-contained. Generalized: verify release binaries on a fresh-VM snapshot rig, never on the build machine; the build machine is definitionally contaminated with developer runtime libraries.
- **Status:** fixed in v0.3.1

### 2026-12-02 : WebView2 renders ~15% larger than the client area, and input coords follow the DOM, not the raster
- **Observed:** In the Tauri inspector, the DOM reports vw=1180/sw=1180 (no overflow), yet elements rasterize past the window edge and the right column gets clipped. `webview.set_zoom(1.0)` from Rust is a no-op on this host. Chasing the scale with CSS zoom was non-monotonic (0.93 clipped again, 0.867 worked), and the first CSS iteration blocked ALL JavaScript because the page's own CSP meta (`script-src 'self'`) rejects inline event handlers.
- **Cost:** well over an hour across build cycles, plus three failed screenshot attempts later: synthetic mouse clicks (SetCursorPos + mouse_event) never reached the WebView2 button, likely because SetForegroundWindow no-ops from a non-interactive shell and WebView2 hit-testing does not track the zoom-scaled raster.
- **Root cause:** Two separate traps. (1) Tauri embeds `ui/dist` at compile time, so HTML edits silently do nothing until you `touch src-tauri/build.rs`. (2) On this machine WebView2's raster scale and the CSS/DOM coordinate space disagree; the stable fix is `document.body.style.zoom = 0.867` as the first script statement, and the CSP needs `'unsafe-inline'` in script-src for any inline handlers.
- **Fix:** Keep the CSP meta with `script-src 'self' 'unsafe-inline'`, set body zoom to 0.867 (do not retune it; the clipping is non-monotonic), and after any `ui/dist` edit run `touch src-tauri/build.rs && cargo build` in `src-tauri/`. For screenshots, use PrintWindow with PW_RENDERFULLCONTENT (renders the window's own pixels, immune to overlap bleed) and drive UI state through a temporary, clearly marked script injection rather than synthetic input; revert and rebuild before shipping.
- **Status:** fixed; the zoom quirk is host-specific, so if the window looks clipped on another machine, re-measure instead of copying 0.867 blindly.

### 2026-12-02 : Xtensa exception-cause tables online do not match ESP32 behavior
- **Observed:** First smoke run of `analyze_crash` reported `exccause: 29 (Coprocessor3)` for a dump whose panic header read `StoreProhibited`.
- **Cost:** about 30 minutes including the fixture cross-check and table rewrite.
- **Root cause:** Generic Xtensa documentation lists load/store prohibited at causes 23/24. On the ESP32 they are 28/29, which the recorded fixture shows directly (EXCCAUSE 0x0000001d, panic StoreProhibited). Any cause table copied from an ISA summary will mislabel ESP32 crashes.
- **Fix:** Rewrote `excause_name` in `src/crash.rs` to the ESP32 table and pinned it with `parses_guru_meditation_fixture`, which asserts 0x1d maps to StoreProhibited. If you extend the parser to ESP32-C3/C5 (RISC-V), note the cause numbers are a different architecture entirely and come from the RISC-V mcause encoding, not this table.
- **Status:** fixed

### 2026-12-02 : rmcp stdio server looks hung on first run
- **Observed:** `cargo run -- --simulate` prints nothing and sits there. No prompt, no banner, Ctrl-C is the only feedback.
- **Cost:** about 20 minutes before checking the rmcp docs closely.
- **Root cause:** This is correct stdio MCP behavior, not a bug. `serve(stdio())` awaits the client's `initialize` request, and a server launched bare in a terminal has no client. The README's own quickstart only makes sense once an MCP client (Inspector, Claude Desktop, the smoke script) attaches.
- **Fix:** None in code. Verification flow: `python tools/mcp_smoke.py` drives raw JSON-RPC over stdio (initialize, tools/list, all four tool calls) and passes end to end. Documented in `docs/ARCHITECTURE.md` known limits.
- **Status:** fixed (documentation + smoke tooling)

### 2026-12-02 : `#[derive(JsonSchema)]` fails with E0433 even though rmcp re-exports schemars
- **Observed:** `error[E0433]: cannot find module or crate 'schemars' in this scope` at the derive site, with `use rmcp::schemars::JsonSchema;` in scope.
- **Cost:** about 15 minutes across two compile cycles.
- **Root cause:** The schemars derive macro generates code with absolute `::schemars` paths. A re-export through `rmcp::schemars` satisfies the trait import but not the generated path, so the crate must be a direct dependency.
- **Fix:** Add `schemars = "1"` to `[dependencies]` in Cargo.toml. rmcp resolves to the same schemars 1.x line, so there is no duplicate-schema drift.
- **Status:** fixed; worth reporting upstream as a docs note for rmcp-macros.

---

## 3. Summary Table

| Date | Area (tool/SDK/OS) | Cost | One-line fix |
|------|--------------------|------|--------------|
| 2026-12-02 | ESP32 crash parsing | 30 min | Pin EXCCAUSE table to a captured dump, not ISA docs |
| 2026-12-02 | rmcp stdio transport | 20 min | Serve blocks by design; verify with tools/mcp_smoke.py |
| 2026-12-02 | schemars + rmcp-macros | 15 min | Add schemars as a direct dependency |
| 2026-12-07 | MSVC release linking | 1 broken release | Static-link the C runtime (`-C target-feature=+crt-static`); verify binaries on a fresh VM, never the build machine |
| 2026-12-02 | WebView2 raster/zoom (Tauri) | 60+ min | `touch src-tauri/build.rs` to re-embed HTML; body zoom 0.867; CSP needs 'unsafe-inline' |

---

## 4. Recommendations for the Vendor or Maintainer

- **rmcp docs:** state explicitly on the stdio transport page that a bare
  server blocks on `initialize` and list a one-file smoke-test pattern
  for verifying a server without a full client. The current "run it and
  see nothing" first-run experience costs every new author time.
- **rmcp-macros docs:** mention that `JsonSchema` derives require
  schemars as a direct dependency; the re-export import compiles the
  trait but not the derive.
- **ESP-IDF docs:** the exception-cause list in the esp_system
  programming guide mixes architectural and chip-specific values. A
  per-chip table (Xtensa LX6/LX7 vs RISC-V) would prevent exactly the
  mislabeling this log's first entry describes.

---

*Last updated: 2026-12-02. Freshness matters: a stale DX log is worse
than none, because it claims to reflect a product it no longer matches.*
