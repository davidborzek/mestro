// the host runs other people's executables; its own code needs no unsafe
#![forbid(unsafe_code)]

//! The plugin host: reads plugin manifests ([`manifest`]) and runs
//! the plugins as supervised child processes speaking the line
//! protocol of `mestro_ipc::plugin` ([`supervisor`]). No UI, nothing above
//! `mestro-os`: it exposes plain data (a plugin's settings, its
//! commands) and the binary maps it into its own schema and
//! dispatch.

pub mod manifest;
pub mod supervisor;
