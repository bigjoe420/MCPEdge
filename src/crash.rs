//! Crash log analysis for ESP-IDF firmware output.
//!
//! Parses the structured fields an ESP-IDF panic emits (Guru Meditation
//! header, EXCCAUSE, EXCVADDR, register dump, backtrace, reset reason)
//! out of a raw serial log window and renders a compact summary.

use serde::Serialize;

/// Known Xtensa exception causes, per the ESP-IDF esp_system docs.
/// LoadProhibited/StoreProhibited are 28/29 on ESP32 (verified against
/// the Guru Meditation fixture in tests/fixtures).
fn excause_name(code: u32) -> &'static str {
    match code {
        0 => "IllegalInstruction",
        1 => "Syscall",
        2 => "InstructionFetchError",
        3 => "LoadStoreError",
        4 => "Level1Interrupt",
        5 => "Alloca",
        6 => "IntegerDivideByZero",
        8 => "Privileged",
        9 => "LoadStoreAlignment",
        12 => "InstrPIFDataError",
        13 => "LoadStorePIFDataError",
        14 => "InstrPIFAddrError",
        15 => "LoadStorePIFAddrError",
        16 => "InstTLBMiss",
        17 => "InstTLBMultiHit",
        18 => "InstFetchPrivilege",
        20 => "LoadStoreTLBMiss",
        21 => "LoadStoreTLBMultiHit",
        22 => "LoadStorePrivilege",
        28 => "LoadProhibited",
        29 => "StoreProhibited",
        32..=39 => "CoprocessorTrap",
        _ => "Unknown",
    }
}

/// A parsed crash report. Every field is optional because a truncated
/// serial window may only contain part of the dump.
#[derive(Debug, Clone, Default, Serialize)]
pub struct CrashReport {
    pub exception: Option<String>,
    pub core: Option<u32>,
    pub excause: Option<u32>,
    pub excause_name: Option<String>,
    pub excvaddr: Option<String>,
    pub pc: Option<String>,
    pub backtrace: Vec<String>,
    pub reset_reason: Option<String>,
    pub watchdog: Option<String>,
    pub register_count: usize,
}

impl CrashReport {
    /// Render the report as plain text for an MCP tool result.
    pub fn to_text(&self) -> String {
        let mut out = String::new();
        match &self.exception {
            Some(e) => out.push_str(&format!("exception: {e}\n")),
            None => out.push_str("exception: (none found in buffer)\n"),
        }
        if let Some(c) = self.core {
            out.push_str(&format!("core: {c}\n"));
        }
        if let (Some(code), Some(name)) = (self.excause, self.excause_name.as_ref()) {
            out.push_str(&format!("exccause: {code} ({name})\n"));
        }
        if let Some(addr) = &self.excvaddr {
            out.push_str(&format!("excvaddr: {addr}\n"));
        }
        if let Some(pc) = &self.pc {
            out.push_str(&format!("pc: {pc}\n"));
        }
        if let Some(wd) = &self.watchdog {
            out.push_str(&format!("watchdog: {wd}\n"));
        }
        if let Some(rst) = &self.reset_reason {
            out.push_str(&format!("reset_reason: {rst}\n"));
        }
        out.push_str(&format!("registers_captured: {}\n", self.register_count));
        if !self.backtrace.is_empty() {
            out.push_str("backtrace:\n");
            for frame in &self.backtrace {
                out.push_str(&format!("  {frame}\n"));
            }
        }
        out.trim_end().to_string()
    }
}

fn hex_field<'a>(line: &'a str, key: &str) -> Option<&'a str> {
    // Matches "PC      : 0x400d3a18" style fields in the register dump.
    let rest = line.split(key).nth(1)?;
    let value = rest.split(':').nth(1)?;
    let value = value.trim().split_whitespace().next()?;
    value.strip_prefix("0x")
}

/// Scan a log window for the most recent crash. Returns `None` when no
/// Guru Meditation block or abort marker is present.
pub fn analyze(log: &str) -> Option<CrashReport> {
    if !log.contains("Guru Meditation Error") && !log.contains("abort() was called") {
        return None;
    }

    let mut report = CrashReport::default();
    for line in log.lines() {
        if let Some(rest) = line.split("Guru Meditation Error:").nth(1) {
            report.core = rest
                .split("Core")
                .nth(1)
                .and_then(|s| s.trim().split_whitespace().next())
                .and_then(|s| s.parse().ok());
            report.exception = rest
                .split("panic'ed (")
                .nth(1)
                .map(|s| s.split(')').next().unwrap_or(s).to_string());
        }
        if let Some(cause) = line
            .split("EXCCAUSE:")
            .nth(1)
            .and_then(|s| s.split_whitespace().next())
            .and_then(|s| u32::from_str_radix(s.strip_prefix("0x").unwrap_or(s), 16).ok())
        {
            report.excause = Some(cause);
            report.excause_name = Some(excause_name(cause).to_string());
        }
        if let Some(addr) = line.split("EXCVADDR:").nth(1) {
            report.excvaddr = Some(
                addr.split_whitespace()
                    .next()
                    .unwrap_or_default()
                    .to_string(),
            );
        }
        if line.contains("PC      :") {
            report.pc = hex_field(line, "PC").map(|s| format!("0x{s}"));
        }
        if line.contains("Backtrace:") {
            let frames: Vec<String> = line
                .split("Backtrace:")
                .nth(1)
                .unwrap_or_default()
                .split_whitespace()
                .map(|s| s.to_string())
                .collect();
            report.backtrace.extend(frames);
        }
        if line.contains("rst:") {
            report.reset_reason = Some(line.trim().to_string());
        }
        if line.contains("task_wdt:") || line.contains("Task watchdog") {
            report.watchdog = Some(line.trim().to_string());
        }
        if line.contains(':') && line.contains("0x") && !line.starts_with("Backtrace") {
            let is_reg = ["PC", "PS", "A0", "A1", "A2", "A3", "A4", "A5", "A6", "A7", "A8", "A9",
                          "A10", "A11", "A12", "A13", "A14", "A15", "SAR", "EXCCAUSE", "EXCVADDR"]
                .iter()
                .any(|k| line.trim_start().starts_with(k));
            if is_reg {
                report.register_count += 1;
            }
        }
    }
    Some(report)
}

#[cfg(test)]
mod tests {
    use super::*;

    const FIXTURE: &str = include_str!("../tests/fixtures/crash_guru_meditation.log");

    #[test]
    fn parses_guru_meditation_fixture() {
        let report = analyze(FIXTURE).expect("fixture contains a crash");
        assert_eq!(report.exception.as_deref(), Some("StoreProhibited"));
        assert_eq!(report.core, Some(0));
        assert_eq!(report.excause, Some(0x1d));
        assert_eq!(report.excvaddr.as_deref(), Some("0x00000000"));
        assert!(report.pc.is_some());
        assert!(!report.backtrace.is_empty());
        assert!(report.reset_reason.is_some());
        assert!(report.watchdog.is_some());
        assert!(report.register_count >= 4); // 4 register-dump lines captured
    }

    #[test]
    fn clean_log_has_no_crash() {
        let log = "I (1024) main: all good\nI (2048) temp: 23.7 C\n";
        assert!(analyze(log).is_none());
    }

    #[test]
    fn truncates_to_requested_lines() {
        // The analyzer must survive a window cut mid-dump.
        let cut = FIXTURE.split("register dump").next().unwrap_or("");
        let report = analyze(cut).expect("abort marker still present");
        assert!(report.exception.is_some() || report.watchdog.is_some());
    }
}
