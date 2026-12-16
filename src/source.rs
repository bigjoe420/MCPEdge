//! Telemetry sources: a live USB serial port, or the built-in simulated
//! replay used by `--simulate` so reviewers without hardware can exercise
//! every MCP tool.

use std::collections::VecDeque;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::sync::mpsc;

/// Default capacity of the rolling telemetry window, in lines.
pub const BUFFER_CAPACITY: usize = 4096;

/// Simulated boot + steady-state telemetry, recorded from an ESP32-P4.
const SIM_TELEMETRY: &str = include_str!("../tests/fixtures/telemetry.log");
/// Simulated Guru Meditation panic, captured after a task watchdog trip.
const SIM_CRASH: &str = include_str!("../tests/fixtures/crash_guru_meditation.log");

/// Which physical (or simulated) source feeds the telemetry buffer.
#[derive(Debug, Clone)]
pub enum SourceKind {
    /// Replay recorded fixtures on a timer. No hardware required.
    Simulated,
    /// Open a USB serial port at the given baud rate.
    Serial { path: String, baud: u32 },
}

/// Full source configuration assembled from CLI flags and environment.
#[derive(Debug, Clone)]
pub struct SourceConfig {
    pub kind: SourceKind,
    /// Channel carrying commands accepted by `send_command` down to the
    /// source task. `None` in read-only mode.
    pub write_enabled: bool,
}

/// A rolling window of recent telemetry lines, shared between the source
/// task and the MCP tool handlers.
#[derive(Clone)]
pub struct TelemetryBuffer {
    inner: Arc<Mutex<VecDeque<String>>>,
    capacity: usize,
}

impl Default for TelemetryBuffer {
    fn default() -> Self {
        Self::new(BUFFER_CAPACITY)
    }
}

impl TelemetryBuffer {
    pub fn new(capacity: usize) -> Self {
        Self {
            inner: Arc::new(Mutex::new(VecDeque::with_capacity(capacity + 1))),
            capacity,
        }
    }

    pub fn push(&self, line: String) {
        let mut guard = match self.inner.lock() {
            Ok(g) => g,
            Err(poisoned) => poisoned.into_inner(),
        };
        guard.push_back(line);
        while guard.len() > self.capacity {
            guard.pop_front();
        }
    }

    /// Return the last `n` lines (or fewer if the buffer is smaller).
    pub fn tail(&self, n: usize) -> Vec<String> {
        let guard = match self.inner.lock() {
            Ok(g) => g,
            Err(poisoned) => poisoned.into_inner(),
        };
        let skip = guard.len().saturating_sub(n);
        guard.iter().skip(skip).cloned().collect()
    }

    /// Return the whole window joined as one string, for crash scanning.
    pub fn snapshot(&self) -> String {
        let guard = match self.inner.lock() {
            Ok(g) => g,
            Err(poisoned) => poisoned.into_inner(),
        };
        guard.iter().cloned().collect::<Vec<_>>().join("\n")
    }

    pub fn len(&self) -> usize {
        match self.inner.lock() {
            Ok(g) => g.len(),
            Err(poisoned) => poisoned.into_inner().len(),
        }
    }
}

/// Run the source loop until the process exits. Spawn this with
/// `tokio::spawn` from the composition root; it never returns on success.
pub async fn run_source(
    kind: SourceKind,
    buffer: TelemetryBuffer,
    command_rx: Option<mpsc::Receiver<String>>,
) -> anyhow::Result<()> {
    match kind {
        SourceKind::Simulated => run_simulated(buffer, command_rx).await,
        SourceKind::Serial { path, baud } => {
            run_serial(path, baud, buffer, command_rx).await
        }
    }
}

/// Stream the simulated telemetry to stdout for a human reader: no MCP
/// client, no agent, nothing to install. One replay cycle loops until
/// Ctrl+C. This is the "see it working in five seconds" path; the
/// walkthrough showed that a silent stdio server reads as broken to a
/// person even when it is healthy.
pub async fn run_demo() -> anyhow::Result<()> {
    use std::io::Write;
    let stdout = std::io::stdout();
    let mut out = stdout.lock();
    let mut emit = |line: &str| -> bool {
        let ok = writeln!(out, "{line}").and_then(|()| out.flush()).is_ok();
        ok
    };
    loop {
        for line in SIM_TELEMETRY.lines() {
            if !emit(line) {
                return Ok(()); // reader gone (pipe closed): exit quietly
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
        // The panic reads better streaming past than dumped at once.
        for line in SIM_CRASH.lines() {
            if !emit(line) {
                return Ok(());
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        if !emit("--- demo cycle complete, replaying (Ctrl+C to stop) ---") {
            return Ok(());
        }
        tokio::time::sleep(Duration::from_secs(2)).await;
    }
}

async fn run_simulated(
    buffer: TelemetryBuffer,
    mut command_rx: Option<mpsc::Receiver<String>>,
) -> anyhow::Result<()> {
    loop {
        for line in SIM_TELEMETRY.lines() {
            buffer.push(line.to_string());
            tokio::select! {
                _ = tokio::time::sleep(Duration::from_millis(200)) => {}
                cmd = async { match &mut command_rx {
                    Some(rx) => rx.recv().await,
                    None => std::future::pending().await,
                } } => {
                    if let Some(cmd) = cmd {
                        buffer.push(format!("SIM: accepted command '{cmd}' (simulated ack)"));
                    }
                }
            }
        }
        // Inject the recorded panic once per cycle so analyze_crash
        // always has material to work with.
        for line in SIM_CRASH.lines() {
            buffer.push(line.to_string());
        }
        buffer.push("--- simulated replay cycle complete ---".to_string());
    }
}

/// Decode one raw frame from the wire into a telemetry line.
///
/// Returns Err if the frame is not valid UTF-8: the caller treats that as
/// a wire-level read error and walks the reconnect path, matching the
/// "corrupt input reconnects" hardening rule.
fn decode_frame(bytes: &[u8]) -> Result<String, std::str::Utf8Error> {
    let text = std::str::from_utf8(bytes)?;
    Ok(text.trim_end_matches(['\r', '\n']).to_string())
}

async fn run_serial(
    path: String,
    baud: u32,
    buffer: TelemetryBuffer,
    mut command_rx: Option<mpsc::Receiver<String>>,
) -> anyhow::Result<()> {
    // Reconnect loop: a physical disconnect must not kill the server.
    loop {
        match tokio_serial::SerialStream::open(
            &tokio_serial::new(path.clone(), baud),
        ) {
            Ok(port) => {
                let (reader, mut writer) = tokio::io::split(port);
                let mut reader = BufReader::new(reader);
                let mut frame = Vec::new();
                loop {
                    frame.clear();
                    tokio::select! {
                        n = tokio::io::AsyncBufReadExt::read_until(
                            &mut reader, b'\n', &mut frame,
                        ) => match n {
                            Ok(0) => break, // port closed
                            Ok(_) => match decode_frame(&frame) {
                                Ok(text) => buffer.push(text),
                                // Corrupt bytes on the wire: same
                                // handling as any read error.
                                Err(_) => break,
                            },
                            Err(_) => break, // read error: reconnect below
                        },
                        cmd = async { match &mut command_rx {
                            Some(rx) => rx.recv().await,
                            None => std::future::pending().await,
                        } } => {
                            match cmd {
                                Some(cmd) => {
                                    use tokio::io::AsyncWriteExt;
                                    let frame = format!("{cmd}\r\n");
                                    if writer.write_all(frame.as_bytes()).await.is_err() {
                                        break;
                                    }
                                    buffer.push(format!("host> {cmd}"));
                                }
                                None => return Ok(()),
                            }
                        }
                    }
                }
            }
            Err(e) => {
                buffer.push(format!("mcpedge: failed to open {path}: {e}"));
            }
        }
        buffer.push(format!(
            "mcpedge: serial disconnected, retrying {path} in 2 s"
        ));
        tokio::time::sleep(Duration::from_secs(2)).await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn buffer_keeps_last_n_lines() {
        let buf = TelemetryBuffer::new(10);
        for i in 0..50 {
            buf.push(format!("line {i}"));
        }
        assert_eq!(buf.len(), 10);
        let tail = buf.tail(3);
        assert_eq!(tail, vec!["line 47", "line 48", "line 49"]);
    }

    #[test]
    fn snapshot_joins_window() {
        let buf = TelemetryBuffer::new(4);
        buf.push("a".into());
        buf.push("b".into());
        assert_eq!(buf.snapshot(), "a\nb");
    }

    #[test]
    fn decode_frame_strips_crlf() {
        assert_eq!(decode_frame(b"kast: alive\r\n").unwrap(), "kast: alive");
        assert_eq!(decode_frame(b"no newline").unwrap(), "no newline");
        assert_eq!(decode_frame(b"\n").unwrap(), "");
    }

    #[test]
    fn decode_frame_rejects_invalid_utf8() {
        // 0xFF can never appear in UTF-8: must be Err so the caller
        // walks the reconnect path.
        assert!(decode_frame(b"\xff\xfe bad frame\n").is_err());
        // A truncated multi-byte sequence is also invalid.
        assert!(decode_frame(b"temp: 24.4 \xe2\x82\n").is_err());
        // Sanity: valid non-ASCII (degree sign) decodes fine.
        assert_eq!(decode_frame("temp: 24.4 °C\n".as_bytes()).unwrap(), "temp: 24.4 °C");
    }
}
