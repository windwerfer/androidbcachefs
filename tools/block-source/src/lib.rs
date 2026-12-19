// SPDX-License-Identifier: GPL-2.0-only
//! Our block sources (docs/contracts/block-source.md): what the engine reads through instead of
//! opening a path itself. The trait, its errors and the bio layer are the engine's
//! (`bcachefs_kernel::os::block_source`, patches 0006 to 0008); the sources are ours. `usb` holds
//! the USB mass-storage codec, the start of the USB source (plan-goal5 section 2).

mod file;
pub mod usb;

pub use file::{FileSource, OpenError};
