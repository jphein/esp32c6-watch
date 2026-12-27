//! Build-time LAN addresses.
//!
//! This repo is public, so no real LAN address is compiled in by default. The
//! real values come from the gitignored `.cargo/config.toml` `[env]` table (see
//! `.cargo/config.example.toml`); an unset variable falls back to an RFC 5737
//! documentation address (192.0.2.0/24), which routes nowhere, so a build made
//! without them fails closed instead of dialling a stranger's network.
//! `tools/lan-addr-audit.sh` keeps private-range addresses out of tracked files.

pub use build_addr::ipv4;
