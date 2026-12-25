// SPDX-License-Identifier: GPL-2.0-only
//! Root and document ids (plan-goal5 4.1): a root is its filesystem's UUID; a document is
//! `UUID:subvol:inum`, stable while the volume is open (documents-provider.md). Ids come back
//! from other apps, so they are parsed strictly: only the form made here is accepted. A document in the
//! rescue place is `UUID:CHOICE:NAMED:subvol:inum` ([`RescueId`]): neither form is ever taken for the other.

use std::fmt;

use abfs_fs_read::SubvolInum;
use bcachefs_kernel::posix::inode_format::BCACHEFS_ROOT_INO;
use bcachefs_kernel::snapshots::format::BCACHEFS_ROOT_SUBVOL;

use crate::rescue::{Choice, Named};

/// @uuid as `bcachefs show-super` prints it: lower-case hex, 8-4-4-4-12.
pub fn uuid_text(uuid: &[u8; 16]) -> String {
    let hex: String = uuid.iter().map(|b| format!("{b:02x}")).collect();
    format!(
        "{}-{}-{}-{}-{}",
        &hex[..8],
        &hex[8..12],
        &hex[12..16],
        &hex[16..20],
        &hex[20..]
    )
}

/// The UUID in @text, if it is exactly as [`uuid_text`] writes one.
pub fn parse_uuid(text: &str) -> Option<[u8; 16]> {
    let hex: String = text.split('-').collect();
    let groups: Vec<usize> = text.split('-').map(str::len).collect();
    if groups != [8, 4, 4, 4, 12] || !hex.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f')) {
        return None;
    }
    let mut uuid = [0u8; 16];
    for (i, byte) in uuid.iter_mut().enumerate() {
        *byte = u8::from_str_radix(&hex[2 * i..2 * i + 2], 16).ok()?;
    }
    Some(uuid)
}

/// A document: an inode of an open filesystem.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DocId {
    pub uuid: [u8; 16],
    pub inum: SubvolInum,
}

/// The root directory of the root subvolume, of every filesystem.
pub const ROOT: SubvolInum = SubvolInum {
    subvol: BCACHEFS_ROOT_SUBVOL,
    inum: BCACHEFS_ROOT_INO as u64,
};

impl fmt::Display for DocId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{}:{}:{}",
            uuid_text(&self.uuid),
            self.inum.subvol,
            self.inum.inum
        )
    }
}

impl DocId {
    /// The document that the root of the filesystem @uuid shows.
    pub fn of_root(uuid: [u8; 16]) -> DocId {
        DocId { uuid, inum: ROOT }
    }

    /// The document @text names, if it is exactly as [`DocId`]'s `Display` writes one.
    pub fn parse(text: &str) -> Option<DocId> {
        let mut parts = text.split(':');
        let (uuid, subvol, inum) = (parts.next()?, parts.next()?, parts.next()?);
        if parts.next().is_some() {
            return None;
        }
        let id = DocId {
            uuid: parse_uuid(uuid)?,
            inum: SubvolInum {
                subvol: subvol.parse().ok()?,
                inum: inum.parse().ok()?,
            },
        };
        // Only the canonical form: no sign, no leading zero.
        (id.to_string() == text).then_some(id)
    }
}

/// A document in the rescue place of an open filesystem: how it is rescued, and as what it was named.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RescueId {
    pub uuid: [u8; 16],
    pub choice: Choice,
    pub named: Named,
    pub inum: SubvolInum,
}

impl fmt::Display for RescueId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let (choice, named) = (self.choice.word(), self.named.word());
        let SubvolInum { subvol, inum } = self.inum;
        let uuid = uuid_text(&self.uuid);
        write!(f, "{uuid}:{choice}:{named}:{subvol}:{inum}")
    }
}

impl RescueId {
    /// The document @text names, if it is exactly as [`RescueId`]'s `Display` writes one.
    pub fn parse(text: &str) -> Option<RescueId> {
        let mut parts = text.splitn(4, ':');
        let (uuid, choice, named) = (parts.next()?, parts.next()?, parts.next()?);
        let doc = DocId::parse(&format!("{uuid}:{}", parts.next()?))?;
        Some(RescueId {
            uuid: doc.uuid,
            choice: Choice::of_word(choice)?,
            named: Named::of_word(named)?,
            inum: doc.inum,
        })
    }
}

/// The filesystem and the inode that the document @text of either place is.
pub fn inode_of(text: &str) -> Option<([u8; 16], SubvolInum)> {
    let normal = DocId::parse(text).map(|id| (id.uuid, id.inum));
    normal.or_else(|| RescueId::parse(text).map(|id| (id.uuid, id.inum)))
}

#[cfg(test)]
mod tests {
    use super::*;

    const UUID: [u8; 16] = [
        0x8a, 0x3c, 0x1e, 0x52, 0x6b, 0x0d, 0x4c, 0x3f, 0x9f, 0x1e, 0x01, 0x23, 0x45, 0x67, 0x89,
        0xab,
    ];

    #[test]
    fn uuids_round_trip_and_nothing_else_parses() {
        let text = uuid_text(&UUID);
        assert_eq!(text, "8a3c1e52-6b0d-4c3f-9f1e-0123456789ab");
        assert_eq!(parse_uuid(&text), Some(UUID));
        for bad in [
            "",
            "8A3C1E52-6B0D-4C3F-9F1E-0123456789AB",
            "8a3c1e526b0d4c3f9f1e0123456789ab",
            "8a3c1e52-6b0d-4c3f-9f1e-0123456789a",
            "8a3c1e52-6b0d-4c3f-9f1e-0123456789abc",
            "8a3c1e52-6b0d-4c3f-9f1e+0123456789ab",
            "8a3c1e5g-6b0d-4c3f-9f1e-0123456789ab",
            "8a3c1e52-6b0d-4c3f-9f1e-012345678\u{e9}",
        ] {
            assert_eq!(parse_uuid(bad), None, "{bad:?}");
        }
    }

    #[test]
    fn doc_ids_round_trip_and_only_their_own_form_parses() {
        let id = DocId {
            uuid: UUID,
            inum: SubvolInum {
                subvol: 1,
                inum: 4096,
            },
        };
        let text = id.to_string();
        assert_eq!(text, "8a3c1e52-6b0d-4c3f-9f1e-0123456789ab:1:4096");
        assert_eq!(DocId::parse(&text), Some(id));
        let uuid = uuid_text(&UUID);
        for bad in [
            format!("{uuid}:1"),
            format!("{uuid}:1:4096:0"),
            format!("{uuid}:+1:4096"),
            format!("{uuid}:01:4096"),
            format!("{uuid}:1:-4096"),
            format!("{uuid}:4294967296:1"),
            format!("{uuid}:1:18446744073709551616"),
            format!("{uuid}: 1:4096"),
            format!("{uuid}::4096"),
            uuid.clone(),
        ] {
            assert_eq!(DocId::parse(&bad), None, "{bad:?}");
        }
    }

    #[test]
    fn an_id_of_one_place_is_never_one_of_the_other() {
        let inum = SubvolInum {
            subvol: 1,
            inum: 4097,
        };
        let normal = DocId { uuid: UUID, inum }.to_string();
        assert_eq!(RescueId::parse(&normal), None);
        assert_eq!(inode_of(&normal), Some((UUID, inum)));
        for (named, word) in [
            (Named::Folder, "folder"),
            (Named::Whole, "whole"),
            (Named::Unverified, "unverified"),
            (Named::Incomplete, "incomplete"),
        ] {
            let id = RescueId {
                uuid: UUID,
                choice: Choice::Zeroes,
                named,
                inum,
            };
            let text = id.to_string();
            assert_eq!(text, format!("{}:zeroes:{word}:1:4097", uuid_text(&UUID)));
            assert_eq!(RescueId::parse(&text), Some(id));
            assert_eq!(DocId::parse(&text), None);
            assert_eq!(inode_of(&text), Some((UUID, inum)));
        }
        let uuid = uuid_text(&UUID);
        for bad in [
            Choice::Zeroes.root_id(&uuid),
            format!("{uuid}:zeroes:1:4097"),
            format!("{uuid}:Zeroes:whole:1:4097"),
            format!("{uuid}:other:whole:1:4097"),
            format!("{uuid}:zeroes:other:1:4097"),
            format!("{uuid}:zeroes:whole:01:4097"),
            format!("{uuid}:zeroes:whole:1:4097:0"),
            format!("{uuid}:zeroes::1:4097"),
        ] {
            assert_eq!(inode_of(&bad), None, "{bad:?}");
            assert_eq!(parse_uuid(&bad), None, "{bad:?}");
        }
    }
}
