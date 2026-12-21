// SPDX-License-Identifier: GPL-2.0-only
//! The open volumes and what the provider asks of them (plan-goal5 4.1). Lives on the engine
//! thread only (`api`): every method runs the engine.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use abfs_fs_read::{Kind as Ino, NamedSource, Stat, SubvolInum, Volume};
use bcachefs_kernel::os::block_source::{BlockSource, SourceError};
use bcachefs_kernel::posix::inode_format::BCACHEFS_ROOT_INO;
use bcachefs_kernel::snapshots::format::BCACHEFS_ROOT_SUBVOL;

use crate::error::{AppError, Kind, Result};
use crate::id::{DocId, uuid_text};
use crate::mime;
use crate::resolve::{self, Tree};
use crate::rows::{DocRow, RootRow, millis};

/// The root directory of the root subvolume: [`Volume::root`], also for a volume not opened.
const ROOT: SubvolInum = SubvolInum {
    subvol: BCACHEFS_ROOT_SUBVOL,
    inum: BCACHEFS_ROOT_INO as u64,
};

/// The summary of a locked root: no key entry in the MVP (plan-goal5 4.2, E9).
const LOCKED: &str = "locked: encrypted, this version takes no key";

/// The bytes a failed call reads again from its source, to learn whether the device is gone.
const PROBE_BYTES: usize = 512;

/// A document's name as last listed, and every directory it was listed in: a directory has one,
/// a regular file with hard links may have several.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Known {
    name: Vec<u8>,
    parents: Vec<SubvolInum>,
}

/// @inum remembered as listed under @name in the directory @dir.
fn remember(
    known: &mut HashMap<SubvolInum, Known>,
    inum: SubvolInum,
    name: Vec<u8>,
    dir: SubvolInum,
) {
    let k = known.entry(inum).or_insert_with(|| Known {
        name: Vec::new(),
        parents: Vec::new(),
    });
    k.name = name;
    if !k.parents.contains(&dir) {
        k.parents.push(dir);
    }
}

/// Whether @inum is @ancestor or below it, by the directories each inode was listed in (@known):
/// no disk read, so a document not listed since the open is not below anything. Each directory
/// is visited once, so a loop in @known (never made by a sound filesystem) ends.
fn below(known: &HashMap<SubvolInum, Known>, ancestor: SubvolInum, inum: SubvolInum) -> bool {
    if inum == ancestor {
        return true;
    }
    let mut seen = HashSet::new();
    let mut todo = vec![inum];
    while let Some(at) = todo.pop() {
        for &dir in known.get(&at).map_or(&[][..], |k| &k.parents) {
            if dir == ancestor {
                return true;
            }
            if seen.insert(dir) {
                todo.push(dir);
            }
        }
    }
    false
}

/// One open filesystem.
struct Open {
    uuid: [u8; 16],
    title: String,
    device: String,
    /// The device, asked directly whether it is gone after a failure (the engine passes only an
    /// errno up, and its reads only text).
    source: Arc<dyn BlockSource>,
    /// None: encrypted, shown locked, never opened.
    vol: Option<Volume>,
    /// Why it is gone (the device was unplugged); its documents are no longer found.
    gone: Option<String>,
    /// Every entry listed since the open, by inode: a document's name and its directory.
    known: HashMap<SubvolInum, Known>,
    /// What each symlink resolved to (`resolve`): None if it is left out.
    links: HashMap<SubvolInum, Option<(SubvolInum, Ino)>>,
}

/// An open volume's tree as [`resolve`] reads it; entries it lists are remembered as known.
struct VolTree<'a> {
    vol: &'a mut Volume,
    known: &'a mut HashMap<SubvolInum, Known>,
}

impl Tree for VolTree<'_> {
    fn root(&self) -> SubvolInum {
        self.vol.root()
    }

    fn parent(&mut self, dir: SubvolInum) -> Option<SubvolInum> {
        self.known.get(&dir).and_then(|k| k.parents.last().copied())
    }

    fn lookup(&mut self, dir: SubvolInum, name: &[u8]) -> Result<Option<(SubvolInum, Ino)>> {
        let entries = self
            .vol
            .read_dir(dir)
            .map_err(|e| AppError::fs(&e, Kind::Io))?;
        let mut found = None;
        for e in entries {
            let entry = e.name.into_encoded_bytes();
            if entry == name {
                found = Some(e.inum);
            }
            remember(self.known, e.inum, entry, dir);
        }
        found
            .map(|inum| Ok((inum, stat(self.vol, inum)?.kind)))
            .transpose()
    }

    fn read_link(&mut self, link: SubvolInum) -> Result<Vec<u8>> {
        self.vol
            .read_link(link)
            .map(std::ffi::OsString::into_encoded_bytes)
            .map_err(|e| AppError::fs(&e, Kind::Io))
    }
}

fn stat(vol: &Volume, inum: SubvolInum) -> Result<Stat> {
    vol.stat(inum).map_err(|e| AppError::fs(&e, Kind::Io))
}

impl Open {
    fn doc_id(&self, inum: SubvolInum) -> String {
        DocId {
            uuid: self.uuid,
            inum,
        }
        .to_string()
    }

    fn vol(&mut self) -> Result<&mut Volume> {
        let title = &self.title;
        self.vol
            .as_mut()
            .ok_or_else(|| AppError::new(Kind::KeyNeeded, format!("{title}: {LOCKED}")))
    }

    /// The inode @inum names on the way to its data: itself, or a symlink's target.
    fn shown(&mut self, inum: SubvolInum) -> Result<Option<(SubvolInum, Stat)>> {
        let vol = self.vol()?;
        let st = stat(vol, inum)?;
        match st.kind {
            Ino::Dir | Ino::File => Ok(Some((inum, st))),
            Ino::Other => Ok(None),
            Ino::Symlink => {
                let target = match self.links.get(&inum) {
                    Some(t) => *t,
                    None => {
                        let Some(dir) = self
                            .known
                            .get(&inum)
                            .and_then(|k| k.parents.last().copied())
                        else {
                            return Ok(None);
                        };
                        let vol = self.vol.as_mut().expect("checked above");
                        let mut tree = VolTree {
                            vol,
                            known: &mut self.known,
                        };
                        let t = resolve::resolve(&mut tree, dir, inum)?;
                        self.links.insert(inum, t);
                        t
                    }
                };
                match target {
                    Some((t, _)) => Ok(Some((t, stat(self.vol()?, t)?))),
                    None => Ok(None),
                }
            }
        }
    }

    /// @inum's row under @name, or None if it is left out (documents-provider.md, *Documents*).
    fn row(&mut self, inum: SubvolInum, name: &[u8]) -> Result<Option<DocRow>> {
        let Some((_, st)) = self.shown(inum)? else {
            return Ok(None);
        };
        let name = String::from_utf8_lossy(name).into_owned();
        let dir = st.kind == Ino::Dir;
        Ok(Some(DocRow {
            document_id: self.doc_id(inum),
            mime: if dir { mime::DIR } else { mime::of_name(&name) },
            name,
            size: (!dir).then_some(st.size),
            mtime_ms: Some(millis(st.mtime.sec, st.mtime.nsec)),
        }))
    }

    fn root_row(&mut self) -> Result<DocRow> {
        let mtime_ms = match &self.vol {
            Some(vol) => {
                let st = stat(vol, ROOT)?;
                Some(millis(st.mtime.sec, st.mtime.nsec))
            }
            None => None,
        };
        Ok(DocRow {
            document_id: self.doc_id(ROOT),
            name: self.title.clone(),
            mime: mime::DIR,
            size: None,
            mtime_ms,
        })
    }

    fn document(&mut self, inum: SubvolInum) -> Result<DocRow> {
        if inum == ROOT {
            return self.root_row();
        }
        self.vol()?;
        let known = self.known.get(&inum).cloned().ok_or_else(|| {
            AppError::new(
                Kind::NotFound,
                format!(
                    "{}: not listed since the volume was opened",
                    self.doc_id(inum)
                ),
            )
        })?;
        self.row(inum, &known.name)?.ok_or_else(|| {
            AppError::new(
                Kind::NotFound,
                format!("{}: not shown (documents-provider.md)", self.doc_id(inum)),
            )
        })
    }

    fn children(&mut self, dir: SubvolInum) -> Result<Vec<DocRow>> {
        if self.vol.is_none() && dir == ROOT {
            return Ok(Vec::new());
        }
        let vol = self.vol()?;
        if stat(vol, dir)?.kind != Ino::Dir {
            return Err(AppError::new(
                Kind::NotADirectory,
                format!("{}: not a directory", self.doc_id(dir)),
            ));
        }
        let entries = vol.read_dir(dir).map_err(|e| AppError::fs(&e, Kind::Io))?;
        let mut rows = Vec::with_capacity(entries.len());
        for e in entries {
            let name = e.name.into_encoded_bytes();
            remember(&mut self.known, e.inum, name.clone(), dir);
            rows.extend(self.row(e.inum, &name)?);
        }
        Ok(rows)
    }

    /// The regular file @inum names (itself or a symlink's target) and its size.
    fn file(&mut self, inum: SubvolInum) -> Result<(SubvolInum, u64)> {
        match self.shown(inum)? {
            Some((file, st)) if st.kind == Ino::File => Ok((file, st.size)),
            _ => Err(AppError::new(
                Kind::NotFound,
                format!("{}: not a regular file", self.doc_id(inum)),
            )),
        }
    }
}

/// Every open volume.
#[derive(Default)]
pub struct Registry {
    volumes: Vec<Open>,
}

impl Registry {
    /// The filesystem on @dev, named @device in its root's summary, opened read-only and
    /// registered; its root id. An encrypted one is registered locked, without an open.
    pub fn open(&mut self, dev: NamedSource, device: &str) -> Result<String> {
        let sb = abfs_fs_read::read_super(&dev).map_err(|e| AppError::fs(&e, Kind::Io))?;
        let root_id = uuid_text(&sb.uuid);
        if self.volumes.iter().any(|v| v.uuid == sb.uuid) {
            return Err(AppError::new(
                Kind::Unsupported,
                format!("{root_id}: a filesystem of this UUID is open already"),
            ));
        }
        let vol = if sb.needs_passphrase {
            None
        } else {
            let fs = abfs_fs_read::open_engine(std::slice::from_ref(&dev), None)
                .map_err(|e| AppError::fs(&e, Kind::Io))?;
            Some(Volume::new(fs).map_err(|e| AppError::fs(&e, Kind::Internal))?)
        };
        let title = match sb.label.as_slice() {
            [] => root_id.clone(),
            label => String::from_utf8_lossy(label).into_owned(),
        };
        self.volumes.push(Open {
            uuid: sb.uuid,
            title,
            device: device.to_string(),
            source: Arc::clone(&dev.source),
            vol,
            gone: None,
            known: HashMap::new(),
            links: HashMap::new(),
        });
        Ok(root_id)
    }

    fn index(&self, uuid: &[u8; 16]) -> Result<usize> {
        self.volumes
            .iter()
            .position(|v| v.uuid == *uuid)
            .ok_or_else(|| AppError::new(Kind::NotFound, format!("{}: not open", uuid_text(uuid))))
    }

    /// The volume @root_id closed and removed; a failure of the engine's close is only logged
    /// (plan-goal5 1.6): the volume is gone either way.
    pub fn close(&mut self, root_id: &str) -> Result<()> {
        let uuid = crate::id::parse_uuid(root_id)
            .ok_or_else(|| AppError::new(Kind::NotFound, format!("{root_id:?}: no root id")))?;
        let open = self.volumes.remove(self.index(&uuid)?);
        if let Some(Err(e)) = open.vol.map(Volume::close) {
            abfs_android_glue::log(
                abfs_android_glue::Priority::Warn,
                &format!("{}: {e}", open.title),
            );
        }
        Ok(())
    }

    /// One row per volume that is not gone.
    pub fn roots(&self) -> Vec<RootRow> {
        self.volumes
            .iter()
            .filter(|v| v.gone.is_none())
            .map(|v| RootRow {
                root_id: uuid_text(&v.uuid),
                title: v.title.clone(),
                summary: match v.vol {
                    Some(_) => v.device.clone(),
                    None => format!("{}; {LOCKED}", v.device),
                },
                document_id: DocId {
                    uuid: v.uuid,
                    inum: ROOT,
                }
                .to_string(),
            })
            .collect()
    }

    /// @f on the volume of the document @id. After an IO error or a timeout the source is read
    /// once more ([`PROBE_BYTES`] at 0): a source that says `Gone` (sticky, block-source.md)
    /// marks the volume gone and makes the error `Gone`.
    fn on<T>(&mut self, id: &str, f: impl FnOnce(&mut Open, SubvolInum) -> Result<T>) -> Result<T> {
        let doc = DocId::parse(id)
            .ok_or_else(|| AppError::new(Kind::NotFound, format!("{id:?}: no document id")))?;
        let i = self.index(&doc.uuid)?;
        let open = &mut self.volumes[i];
        if let Some(why) = &open.gone {
            return Err(AppError::new(Kind::Gone, why.clone()));
        }
        let mut result = f(open, doc.inum);
        if let Err(e) = &mut result {
            if matches!(e.kind, Kind::Io | Kind::Timeout)
                && open.source.read_at(0, &mut [0; PROBE_BYTES]) == Err(SourceError::Gone)
            {
                e.kind = Kind::Gone;
            }
            if e.kind == Kind::Gone {
                open.gone = Some(e.msg.clone());
            }
        }
        result
    }

    /// The document @id's row.
    pub fn document(&mut self, id: &str) -> Result<DocRow> {
        self.on(id, Open::document)
    }

    /// The rows of the directory @id's entries that are shown.
    pub fn children(&mut self, id: &str) -> Result<Vec<DocRow>> {
        self.on(id, Open::children)
    }

    /// Whether the document @id is the document @parent or below it (documents-provider.md,
    /// *Trees*), by the directories it was listed in since its volume opened; false for an id
    /// that is not ours, of two volumes, of a volume not open or gone, or not listed.
    pub fn is_child(&self, parent: &str, id: &str) -> bool {
        let (Some(parent), Some(doc)) = (DocId::parse(parent), DocId::parse(id)) else {
            return false;
        };
        self.volumes
            .iter()
            .find(|v| v.uuid == doc.uuid && v.gone.is_none())
            .is_some_and(|v| parent.uuid == doc.uuid && below(&v.known, parent.inum, doc.inum))
    }

    /// The size of the regular file @id.
    pub fn size(&mut self, id: &str) -> Result<u64> {
        self.on(id, |open, inum| open.file(inum).map(|(_, size)| size))
    }

    /// Up to @len bytes of the regular file @id from @offset: fewer only at its end.
    pub fn read(&mut self, id: &str, offset: u64, len: usize) -> Result<Vec<u8>> {
        self.on(id, |open, inum| {
            let (file, _) = open.file(inum)?;
            let mut buf = vec![0; len];
            let n = open
                .vol()?
                .read_at(file, offset, &mut buf)
                .map_err(|e| AppError::fs(&e, Kind::Io))?;
            buf.truncate(n);
            Ok(buf)
        })
    }

    /// A line per volume, for the status text.
    pub fn status(&self) -> Vec<String> {
        self.volumes
            .iter()
            .map(|v| {
                let state = match (&v.gone, &v.vol) {
                    (Some(why), _) => format!("gone: {why}"),
                    (None, Some(_)) => "open, read-only".to_string(),
                    (None, None) => LOCKED.to_string(),
                };
                format!(
                    "{} ({}) on {}: {state}",
                    v.title,
                    uuid_text(&v.uuid),
                    v.device
                )
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ino(inum: u64) -> SubvolInum {
        SubvolInum { subvol: 1, inum }
    }

    /// Each (inode, directory) as listed, in order.
    fn listed(entries: &[(u64, u64)]) -> HashMap<SubvolInum, Known> {
        let mut known = HashMap::new();
        for &(inum, dir) in entries {
            remember(
                &mut known,
                ino(inum),
                format!("n{inum}").into_bytes(),
                ino(dir),
            );
        }
        known
    }

    #[test]
    fn below_follows_the_listed_directories_up() {
        // The root 1; /a 2, /a/b 3, /a/b/f 4, /c 5, /c/g 6.
        let known = listed(&[(2, 1), (3, 2), (4, 3), (5, 1), (6, 5)]);
        for (ancestor, inum) in [(1, 4), (2, 4), (3, 4), (1, 6), (5, 6), (4, 4), (1, 1)] {
            assert!(
                below(&known, ino(ancestor), ino(inum)),
                "{inum} below {ancestor}"
            );
        }
        for (ancestor, inum) in [(4, 3), (2, 1), (5, 4), (3, 6), (2, 6), (1, 7), (7, 4)] {
            assert!(
                !below(&known, ino(ancestor), ino(inum)),
                "{inum} not below {ancestor}"
            );
        }
        // Another subvolume's inode of the same number is another document.
        let other = SubvolInum { subvol: 2, inum: 4 };
        assert!(!below(&known, ino(1), other));
    }

    #[test]
    fn a_hard_link_is_below_each_directory_it_was_listed_in() {
        // f 4 listed in /a 2, then in /c 5: below both, its name the latest.
        let known = listed(&[(2, 1), (5, 1), (4, 2), (4, 5), (4, 2)]);
        assert!(below(&known, ino(2), ino(4)));
        assert!(below(&known, ino(5), ino(4)));
        assert_eq!(known[&ino(4)].parents, [ino(2), ino(5)]);
        assert_eq!(known[&ino(4)].name, b"n4");
    }

    #[test]
    fn a_loop_of_directories_ends() {
        // 2 in 3, 3 in 2: never made by a sound filesystem; the walk still ends.
        let known = listed(&[(2, 3), (3, 2), (4, 2)]);
        assert!(below(&known, ino(3), ino(4)));
        assert!(!below(&known, ino(1), ino(4)));
    }
}
