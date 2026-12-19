// SPDX-License-Identifier: GPL-2.0-only
//! The manifest of a walked tree, in the format scripts/tree-manifest.py defines: one line per
//! entry, sorted by path, tab-separated: type, size, sha256, path, symlink target. Written by the
//! Android smoke test's library and by tools/host-smoke, whose run compares it with the Python
//! manifest of the copied tree byte for byte.

use std::os::unix::ffi::OsStrExt;
use std::path::Path;

use sha2::{Digest, Sha256};

use crate::{Entry, Result, Visit};

/// The manifest's lines, each with its path to sort by.
#[derive(Default)]
pub struct Manifest(Vec<(Vec<u8>, Vec<u8>)>);

fn hex(digest: &[u8]) -> String {
    digest.iter().map(|b| format!("{b:02x}")).collect()
}

impl Manifest {
    /// The line of @entry at @rel. A file's data is pulled through here, and each piece is also
    /// handed to @piece (a copy, for instance) before it is hashed.
    pub fn record(
        &mut self,
        rel: &Path,
        entry: Entry,
        mut piece: impl FnMut(&[u8]) -> Result<()>,
    ) -> Result<()> {
        let path = rel.as_os_str().as_bytes();
        let (kind, size, sha, target): (&[u8], String, String, &[u8]) = match entry {
            Entry::Dir => (b"d", "-".into(), "-".into(), b"-"),
            Entry::File(data) => {
                let mut sha = Sha256::new();
                while let Some(bytes) = data.next_chunk()? {
                    piece(bytes)?;
                    sha.update(bytes);
                }
                (b"f", data.size().to_string(), hex(&sha.finalize()), b"-")
            }
            // The size and hash of a symlink are those of its target.
            Entry::Symlink(t) => (
                b"l",
                t.len().to_string(),
                hex(&Sha256::digest(t.as_bytes())),
                t.as_bytes(),
            ),
        };
        let line = [kind, size.as_bytes(), sha.as_bytes(), path, target].join(&b'\t');
        self.0.push((path.to_vec(), line));
        Ok(())
    }

    /// The manifest's bytes, sorted by path as tree-manifest.py sorts them, each line ending in
    /// a newline.
    pub fn into_bytes(mut self) -> Vec<u8> {
        self.0.sort();
        self.0
            .into_iter()
            .flat_map(|(_, line)| line.into_iter().chain(*b"\n"))
            .collect()
    }
}

impl Visit for Manifest {
    fn image_fd(&mut self, _fd: &str, _flags: u32) {}

    fn entry(&mut self, rel: &Path, entry: Entry) -> Result<()> {
        self.record(rel, entry, |_| Ok(()))
    }
}
