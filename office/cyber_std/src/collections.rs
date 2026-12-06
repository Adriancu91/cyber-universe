//! `HashMap` / `HashSet` from `hashbrown` (the same table std uses inside), the rest from `alloc`.
pub use alloc::collections::*;
pub use hashbrown::{HashMap, HashSet};

pub mod hash_map {
    pub use hashbrown::hash_map::*;
    pub use hashbrown::DefaultHashBuilder as RandomState;
    pub use crate::hash::DefaultHasher;
}
pub mod hash_set {
    pub use hashbrown::hash_set::*;
}
