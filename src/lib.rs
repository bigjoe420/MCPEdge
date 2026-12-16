//! MCPEdge: an MCP server that bridges live ESP32 USB serial telemetry
//! into AI coding agents. See README.md for the quickstart.

pub mod crash;
pub mod server;
pub mod source;

pub use server::MCPEdgeServer;
pub use source::{SourceConfig, SourceKind, TelemetryBuffer, run_demo, run_source};
