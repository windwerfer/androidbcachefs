// SPDX-License-Identifier: GPL-2.0-only
//! A symlink shown as its target (decision E7, documents-provider.md, *Documents*): only when the
//! target is relative and resolves below the root, through at most [`MAX_LINKS`] links; an
//! absolute target, one that leaves the root, a dangling one or one of another kind is left out.

use std::collections::VecDeque;

use abfs_fs_read::{Kind, SubvolInum};

use crate::error::Result;

/// The most symlinks followed for one: Linux's `MAXSYMLINKS`.
pub const MAX_LINKS: u32 = 40;

/// What resolving needs of a filesystem.
pub trait Tree {
    fn root(&self) -> SubvolInum;
    /// The directory that holds @dir; never asked for the root. An error if it cannot be told: every
    /// directory but the root has one.
    fn parent(&mut self, dir: SubvolInum) -> Result<SubvolInum>;
    /// The entry @name of the directory @dir and its kind, or None if there is none.
    fn lookup(&mut self, dir: SubvolInum, name: &[u8]) -> Result<Option<(SubvolInum, Kind)>>;
    /// The symlink @link's target.
    fn read_link(&mut self, link: SubvolInum) -> Result<Vec<u8>>;
}

/// The components of a relative @target; None if it is absolute or empty.
fn components(target: &[u8]) -> Option<VecDeque<Vec<u8>>> {
    if target.is_empty() || target[0] == b'/' {
        return None;
    }
    Some(target.split(|&b| b == b'/').map(<[u8]>::to_vec).collect())
}

/// What the symlink @link, an entry of the directory @dir, shows: the directory or regular file
/// it resolves to, or None if it is left out. An error is an error of the reads on the way.
pub fn resolve(
    tree: &mut impl Tree,
    dir: SubvolInum,
    link: SubvolInum,
) -> Result<Option<(SubvolInum, Kind)>> {
    let mut links = 1;
    let Some(mut pending) = components(&tree.read_link(link)?) else {
        return Ok(None);
    };
    let mut at = (dir, Kind::Dir);
    while let Some(name) = pending.pop_front() {
        let (dir, kind) = at;
        if kind != Kind::Dir {
            return Ok(None);
        }
        match name.as_slice() {
            b"" | b"." => {}
            b".." => {
                if dir == tree.root() {
                    return Ok(None);
                }
                at = (tree.parent(dir)?, Kind::Dir);
            }
            _ => match tree.lookup(dir, &name)? {
                None => return Ok(None),
                Some((next, Kind::Symlink)) => {
                    links += 1;
                    if links > MAX_LINKS {
                        return Ok(None);
                    }
                    let Some(more) = components(&tree.read_link(next)?) else {
                        return Ok(None);
                    };
                    for c in more.into_iter().rev() {
                        pending.push_front(c);
                    }
                }
                Some(found) => at = found,
            },
        }
    }
    Ok(matches!(at.1, Kind::Dir | Kind::File).then_some(at))
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;

    use super::*;
    use crate::error::{AppError, Kind as ErrorKind};

    fn ino(inum: u64) -> SubvolInum {
        SubvolInum { subvol: 1, inum }
    }

    /// A tree in memory: root 1; entries by (dir, name); symlink targets.
    struct Mem {
        entries: HashMap<(u64, Vec<u8>), (u64, Kind)>,
        parents: HashMap<u64, u64>,
        targets: HashMap<u64, Vec<u8>>,
    }

    impl Tree for Mem {
        fn root(&self) -> SubvolInum {
            ino(1)
        }
        fn parent(&mut self, dir: SubvolInum) -> Result<SubvolInum> {
            let parent = self.parents.get(&dir.inum).copied().map(ino);
            parent.ok_or_else(|| AppError::new(ErrorKind::Damaged, "no parent"))
        }
        fn lookup(&mut self, dir: SubvolInum, name: &[u8]) -> Result<Option<(SubvolInum, Kind)>> {
            Ok(self
                .entries
                .get(&(dir.inum, name.to_vec()))
                .map(|&(i, k)| (ino(i), k)))
        }
        fn read_link(&mut self, link: SubvolInum) -> Result<Vec<u8>> {
            Ok(self.targets[&link.inum].clone())
        }
    }

    /// /a (dir 2) holding f (file 3) and sub (dir 4); /top (file 5); /dev (other 6); then links.
    fn tree(links: &[(u64, u64, &str, &str)]) -> Mem {
        let mut m = Mem {
            entries: HashMap::new(),
            parents: HashMap::from([(2, 1), (4, 2)]),
            targets: HashMap::new(),
        };
        for (dir, name, i, k) in [
            (1, "a", 2, Kind::Dir),
            (2, "f", 3, Kind::File),
            (2, "sub", 4, Kind::Dir),
            (1, "top", 5, Kind::File),
            (1, "dev", 6, Kind::Other),
        ] {
            m.entries.insert((dir, name.into()), (i, k));
        }
        for &(dir, i, name, target) in links {
            m.entries.insert((dir, name.into()), (i, Kind::Symlink));
            m.targets.insert(i, target.into());
        }
        m
    }

    fn shown(links: &[(u64, u64, &str, &str)], dir: u64, link: u64) -> Option<u64> {
        resolve(&mut tree(links), ino(dir), ino(link))
            .expect("no read fails")
            .map(|(i, _)| i.inum)
    }

    #[test]
    fn relative_targets_below_the_root_resolve() {
        assert_eq!(shown(&[(1, 10, "l", "top")], 1, 10), Some(5));
        assert_eq!(shown(&[(1, 10, "l", "a/./f")], 1, 10), Some(3));
        assert_eq!(shown(&[(4, 10, "l", "../f")], 4, 10), Some(3));
        assert_eq!(shown(&[(4, 10, "l", "../../top")], 4, 10), Some(5));
        assert_eq!(shown(&[(1, 10, "l", "a/sub/")], 1, 10), Some(4));
        // A chain: l -> m -> a/f.
        assert_eq!(
            shown(&[(1, 10, "l", "m"), (1, 11, "m", "a/f")], 1, 10),
            Some(3)
        );
        // A link inside the path, resolved where it is: a/up -> .. (the root).
        assert_eq!(
            shown(&[(1, 10, "l", "a/up/top"), (2, 11, "up", "..")], 1, 10),
            Some(5)
        );
    }

    #[test]
    fn symlinks_to_directories_resolve_to_the_directory() {
        let dir = |links: &[(u64, u64, &str, &str)], at: u64, link: u64| {
            resolve(&mut tree(links), ino(at), ino(link)).expect("no read fails")
        };
        assert_eq!(dir(&[(1, 10, "d", "a")], 1, 10), Some((ino(2), Kind::Dir)));
        assert_eq!(
            dir(&[(4, 10, "d", "../sub/.")], 4, 10),
            Some((ino(4), Kind::Dir))
        );
        // To the directory that holds it, and to the root.
        assert_eq!(dir(&[(2, 10, "d", ".")], 2, 10), Some((ino(2), Kind::Dir)));
        assert_eq!(dir(&[(2, 10, "d", "..")], 2, 10), Some((ino(1), Kind::Dir)));
        // A chain of symlinks to directories: c -> b -> d/sub, d -> a.
        let chain = [(1, 10, "c", "b"), (1, 11, "b", "d/sub"), (1, 12, "d", "a")];
        assert_eq!(dir(&chain, 1, 10), Some((ino(4), Kind::Dir)));
        // A file through a symlink to a directory: d/f, d -> a.
        assert_eq!(
            dir(&[(1, 10, "l", "d/f"), (1, 11, "d", "a")], 1, 10),
            Some((ino(3), Kind::File))
        );
        // A symlink to a directory's .. goes up from the directory it reached, not the link's.
        assert_eq!(
            dir(&[(1, 10, "l", "s/.."), (1, 11, "s", "a/sub")], 1, 10),
            Some((ino(2), Kind::Dir))
        );
    }

    #[test]
    fn broken_escaping_and_looping_symlinks_to_directories_are_left_out() {
        for (links, dir, link) in [
            // Broken: the directory is not there, or a name below it is not.
            (vec![(1, 10, "d", "gone/")], 1, 10),
            (vec![(1, 10, "d", "a/nothing/sub")], 1, 10),
            // Escaping: above the root, directly or through another link.
            (vec![(2, 10, "d", "../..")], 2, 10),
            (vec![(1, 10, "d", "e/a"), (1, 11, "e", "..")], 1, 10),
            (vec![(1, 10, "d", "/")], 1, 10),
            // Loops: two links naming each other, and a link through itself.
            (vec![(1, 10, "d", "e/"), (1, 11, "e", "d/")], 1, 10),
            (vec![(1, 10, "d", "d/sub")], 1, 10),
            // A directory link below a file.
            (vec![(1, 10, "d", "top/a")], 1, 10),
        ] {
            assert_eq!(shown(&links, dir, link), None, "{links:?}");
        }
    }

    #[test]
    fn everything_else_is_left_out() {
        for (links, dir, link) in [
            (vec![(1, 10, "l", "/etc/passwd")], 1, 10),
            (vec![(1, 10, "l", "")], 1, 10),
            (vec![(1, 10, "l", "..")], 1, 10),
            (vec![(2, 10, "l", "../../a/f")], 2, 10),
            (vec![(1, 10, "l", "missing")], 1, 10),
            (vec![(1, 10, "l", "top/x")], 1, 10),
            (vec![(1, 10, "l", "dev")], 1, 10),
            (vec![(1, 10, "l", "l")], 1, 10),
            (vec![(1, 10, "l", "m"), (1, 11, "m", "/top")], 1, 10),
        ] {
            assert_eq!(shown(&links, dir, link), None, "{links:?}");
        }
    }

    #[test]
    fn a_parent_that_cannot_be_told_is_an_error_and_not_a_link_that_leads_nowhere() {
        let mut tree = tree(&[(4, 10, "l", "../f"), (4, 11, "m", "./../sub/../f")]);
        tree.parents.remove(&4);
        for link in [10, 11] {
            let e = resolve(&mut tree, ino(4), ino(link)).expect_err("no parent");
            assert_eq!(e.kind, ErrorKind::Damaged);
        }
    }

    #[test]
    fn at_most_forty_links() {
        // l0 -> l1 -> ... -> l(n-1) -> top: n links in all.
        let chain = |n: u64| -> Vec<(u64, u64, String, String)> {
            (0..n)
                .map(|i| {
                    let target = if i + 1 == n {
                        "top".to_string()
                    } else {
                        format!("l{}", i + 1)
                    };
                    (1, 100 + i, format!("l{i}"), target)
                })
                .collect()
        };
        for (n, want) in [(40, Some(5)), (41, None)] {
            let owned = chain(n);
            let links: Vec<(u64, u64, &str, &str)> = owned
                .iter()
                .map(|(d, i, n, t)| (*d, *i, n.as_str(), t.as_str()))
                .collect();
            assert_eq!(shown(&links, 1, 100), want, "{n} links");
        }
    }
}
