// SPDX-License-Identifier: GPL-2.0-only
//! An image as a source that changes or fails reads once it is told to, and the documents on it: for
//! the tests that need the images of scripts/make-test-image.sh.

use std::ffi::CString;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use abfs_app::api;
use abfs_app::rows::Value;
use abfs_block_source::FileSource;
use abfs_fs_read::NamedSource;
use bcachefs_kernel::os::block_source::{BlockSource, SourceError};

/// What becomes of a read.
#[derive(Debug, Clone, PartialEq)]
pub enum Act {
    Pass,
    /// Its first bytes are inverted, a compressed extent's header among them, a btree node's checksum
    /// and magic.
    Flip,
    Fail(SourceError),
}

pub const FLIPPED: usize = 24;

/// What becomes of the reads from now on: @after of them pass, the next one gets @first, as does
/// every later one at its place (the engine reads again what was wrong) until it got it @turns times,
/// the others @rest. @reads is where they read.
#[derive(Debug, Clone)]
pub struct Rule {
    pub after: usize,
    pub place: Option<u64>,
    pub first: Act,
    pub turns: usize,
    pub rest: Act,
    pub reads: Vec<u64>,
}

/// @first at the first place read, or at @place, @turns times, and @rest otherwise.
pub fn at(place: Option<u64>, first: Act, turns: usize, rest: Act) -> Rule {
    Rule {
        after: 0,
        place,
        first,
        turns,
        rest,
        reads: Vec::new(),
    }
}

pub fn every(act: Act) -> Rule {
    at(None, act.clone(), usize::MAX, act)
}

pub struct Acting {
    pub image: FileSource,
    pub rule: Arc<Mutex<Rule>>,
}

impl BlockSource for Acting {
    fn size(&self) -> u64 {
        self.image.size()
    }

    fn logical_block_size(&self) -> u32 {
        self.image.logical_block_size()
    }

    fn read_at(&self, offset: u64, buf: &mut [u8]) -> Result<(), SourceError> {
        let act = {
            let mut rule = self.rule.lock().unwrap();
            rule.reads.push(offset);
            if rule.after > 0 {
                rule.after -= 1;
                Act::Pass
            } else if *rule.place.get_or_insert(offset) == offset && rule.turns > 0 {
                rule.turns -= 1;
                rule.first.clone()
            } else {
                rule.rest.clone()
            }
        };
        if let Act::Fail(e) = act {
            return Err(e);
        }
        self.image.read_at(offset, buf)?;
        if act == Act::Flip {
            buf.iter_mut().take(FLIPPED).for_each(|b| *b = !*b);
        }
        Ok(())
    }
}

pub fn images() -> PathBuf {
    if let Some(dir) = std::env::var_os("ABFS_APP_IMAGES") {
        return dir.into();
    }
    let abfs = std::env::var_os("ABFS").unwrap_or_else(|| "/var/tmp/abfs".into());
    Path::new(&abfs).join("images")
}

pub fn named(source: Arc<dyn BlockSource>) -> NamedSource {
    NamedSource {
        name: CString::new("errors.img").unwrap(),
        source,
    }
}

/// The document at @path below the root of @root, each folder listed on the way.
pub fn find(root: &str, path: &str) -> String {
    path.split('/').fold(format!("{root}:1:4096"), |dir, name| {
        let table = api::children(dir, None).unwrap_or_else(|e| panic!("{path}: {e}"));
        let column = |name: &str| table.columns.iter().position(|c| c == name).unwrap();
        let (id, shown) = (column("document_id"), column("_display_name"));
        let row = table
            .rows
            .iter()
            .find(|r| r[shown] == Value::Str(name.into()))
            .unwrap_or_else(|| panic!("{path}: no {name}"));
        match &row[id] {
            Value::Str(id) => id.clone(),
            v => panic!("{path}: {v:?}"),
        }
    })
}
