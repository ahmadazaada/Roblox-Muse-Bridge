//! Native MCP gateway and bounded Windows process ownership.
#[cfg(all(windows, feature = "network"))]
pub mod cloudflared;
pub mod config;
pub mod credentials;
pub mod diagnostics;
pub mod endpoint;
#[cfg(feature = "network")]
pub mod gateway;
pub mod listener;
#[cfg(feature = "network")]
pub mod mcp;
#[cfg(windows)]
pub mod process;
pub mod provenance;
pub mod state;
#[cfg(feature = "network")]
pub mod supervisor;
