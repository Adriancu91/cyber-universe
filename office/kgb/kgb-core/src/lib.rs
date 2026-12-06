//! K.G.B. core services (Master Plan §4, Etapa 1).
//!
//! Everything here is UI-free and testable without a window. The desktop app
//! (`app/src-tauri`) is a thin command layer over this crate.

// --- Cyber Universe OS (office/kgb/PATCH.md): on the OS, `std` is cyber_std (the same paths, over the OS calls).
#![cfg_attr(target_os = "none", no_std, feature(prelude_import), allow(internal_features))]
#[cfg(target_os = "none")]
#[macro_use]
extern crate cyber_std as std;
#[cfg(target_os = "none")]
#[prelude_import]
#[allow(unused_imports)]
use std::prelude::rust_2024::*;
// ---

/// Version of the core API that modules declare compatibility with.
pub const CORE_VERSION: &str = env!("CARGO_PKG_VERSION");

pub mod activities;
pub mod anaf;
pub mod backup;
pub mod blobs;
pub mod chat;
pub mod conflicts;
pub mod documents;
pub mod error;
pub mod files;
pub mod fx;
pub mod identity;
pub mod ids;
pub mod invites;
pub mod log;
pub mod manifest;
pub mod modules;
#[cfg(not(target_os = "none"))] // Cyber Universe OS (PATCH.md): RSS needs quick-xml (std)
pub mod news;
pub mod notifications;
pub mod org;
pub mod partners;
pub mod peers;
pub mod phones;
pub mod presence;
pub mod profiles;
pub mod radio;
pub mod registry;
pub mod replication;
pub mod schema;
pub mod settings;
pub mod sources;
pub mod weather;
pub mod workspace;

pub use error::{CoreError, CoreResult};
