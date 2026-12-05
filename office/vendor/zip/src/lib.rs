#![cfg_attr(target_os = "none", no_std, feature(prelude_import), allow(internal_features))]
#![doc = include_str!("../README.md")]
#![cfg_attr(docsrs, feature(doc_cfg))]
#![warn(clippy::all, rust_2018_idioms)]
#![deny(
    missing_docs,
    clippy::all,
    clippy::missing_panics_doc,
    clippy::cargo,
    clippy::panic,
    clippy::cast_lossless,
    clippy::decimal_literal_representation,
    clippy::must_use_candidate
)]
#![cfg_attr(not(test), deny(clippy::unwrap_used, clippy::expect_used))]
#![allow(unexpected_cfgs)] // Needed for cfg(fuzzing)
#![allow(clippy::multiple_crate_versions)] // https://github.com/rust-lang/rust-clippy/issues/16440
#[cfg(target_os = "none")]
#[macro_use]
extern crate cyber_std as std;
#[cfg(target_os = "none")]
#[prelude_import]
#[allow(unused_imports)]
use std::prelude::rust_2024::*;
/// Cyber Universe OS: `indexmap` without `std` has no default hasher, so the map names it (see PATCH.md).
#[cfg(target_os = "none")]
pub(crate) type IndexMap<K, V> = indexmap::IndexMap<K, V, std::collections::hash_map::RandomState>;
#[cfg(not(target_os = "none"))]
pub(crate) use indexmap::IndexMap;
pub use crate::compression::{CompressionMethod, SUPPORTED_COMPRESSION_METHODS};
pub use crate::datetime::DateTime;
pub use crate::format::aes::AesMode;
pub use crate::format::system::System;
pub use crate::format::{ZIP64_BYTES_THR, ZIP64_ENTRY_THR};
pub use crate::read::HasZipMetadata;
pub use crate::read::{ZipArchive, ZipReadOptions};
pub use crate::write::{PreparedZipFile, ZipWriter};

#[cfg(feature = "aes-crypto")]
mod aes;
#[cfg(feature = "aes-crypto")]
pub use aes::AesSalt;
#[cfg(feature = "aes-crypto")]
mod aes_ctr;
mod compression;
mod cp437;
mod crc32;
mod datetime;
pub mod extra_fields;
mod format;
mod path;
pub mod read;
pub mod result;
mod types;
pub mod write;
mod zipcrypto;
pub use extra_fields::ExtraField;
#[cfg(feature = "legacy-zip")]
mod legacy;

pub mod unstable;
