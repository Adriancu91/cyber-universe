//! K.G.B. Storage Engine.
//!
//! Database-free store (Master Plan §9, decisions D-005, D-006). Taken over
//! unchanged from the Etapa 0 spike `spikes/s1-storage` (see
//! `docs/spikes/S1_REZULTATE.md`). Etapa 1 uses it as-is; Etapa 2 hardens it
//! (binary format, incremental compaction, unindexed filter target).
//!
//! Design: append-only framed journal (CRC32 per frame, atomic multi-op
//! transactions) + in-memory key directory and secondary indexes rebuilt on open
//! + compaction into fresh segments + content-addressed blobs.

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

pub mod codec;
pub mod error;
pub mod frame;
pub mod fsutil;
mod index;
mod keydir;
pub mod maintenance;
pub mod model;
pub mod query;
pub mod store;
pub mod sync;

pub use error::{Error, Result};
pub use maintenance::{
    BackupInfo, CompactReport, PurgeReport, RepairReport, StepReport, repair, restore_backup, verify_backup,
};
pub use model::{DeviceId, Fields, Op, RecordState, Rev};
pub use query::{Cond, Query, QueryResult, Sort};
pub use store::{Durability, FORMAT_VERSION, MIN_FORMAT_VERSION, Options, RecoveryReport, Store, Write};
pub use sync::{Conflict, SyncReport, VersionVector, sync_pair};
