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
                let mut lines = BufReader::new(reader).lines();
                loop {
                    tokio::select! {
                        line = lines.next_line() => match line {
                            Ok(Some(text)) => buffer.push(text),
                            Ok(None) => break, // port closed
                            Err(_) => break,    // read error: reconnect below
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
}
