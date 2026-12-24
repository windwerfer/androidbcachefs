// SPDX-License-Identifier: GPL-2.0-only
//! Where the images are, and a source with a name: for all tests that open disks.

use std::ffi::CString;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use abfs_fs_read::NamedSource;
use bcachefs_kernel::os::block_source::BlockSource;

/// Where scripts/host-smoke.sh has the images.
pub fn images() -> PathBuf {
    if let Some(dir) = std::env::var_os("ABFS_APP_IMAGES") {
        return dir.into();
    }
    let abfs = std::env::var_os("ABFS").unwrap_or_else(|| "/var/tmp/abfs".into());
    Path::new(&abfs).join("images")
}

/// @source as the app opens it.
pub fn named(source: Arc<dyn BlockSource>) -> NamedSource {
    NamedSource {
        name: CString::new("errors.img").unwrap(),
        source,
    }
}
