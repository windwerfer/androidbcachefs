// SPDX-License-Identifier: GPL-2.0-only
//! The app's native library, `abfs-app` (plan-goal5 S7): the registry of open volumes, document
//! ids, the DocumentsProvider's rows in the projection Java passes, symlinks and types filtered
//! (documents-provider.md, decision E7), the MIME type, error kinds, and the hand-written JNI
//! calls that throw what Android expects (jni-boundary.md, decision E2). Every engine call runs on
//! tools/android-glue's engine thread. Java does only what has no other entry (plan-goal5 1.3).

pub mod api;
pub mod error;
mod foreign;
pub mod id;
mod jni;
pub mod losses;
pub mod mime;
mod news;
pub mod notices;
mod registry;
pub mod report;
pub mod rescue;
pub mod resolve;
pub mod rows;
pub mod screen;
pub mod settings;
pub mod state;
pub mod view;
