// SPDX-License-Identifier: GPL-2.0-only
//! The btree nodes of an image and their keys, and changes to them with the checksums made again: how
//! the tests damage what the disk says of itself, naming each byte.

use std::mem::offset_of;
use std::ops::Range;

use bcachefs_kernel::data::checksum::{CHACHA_BLOCK_SIZE, NONCE_POLY, chacha20, csum_vstruct};
use bcachefs_kernel::format::{
    Bkey, BkeyP, BkeyType, Bpos, Bset, Btree, BtreeNodeEntry, BtreeNodeFirstEntry, Csum, CsumType,
    EncryptedKey, Key, Nonce, SbHead,
};
use bcachefs_kernel::os::crypto::{KeyInit, Poly1305};
use bcachefs_kernel::util::vstructs::{Head, Unvalidated, cast_plain, plain_bytes};

pub const SB_AT: usize = 4096;
pub const SECTOR: usize = 512;

/// Bytes put over an image's at an offset.
pub type Patch = (u64, Vec<u8>);

/// A btree node an undamaged walk read: where, whose, and the byte ranges of its bsets, each from
/// its checksum on.
pub struct Node {
    pub at: usize,
    pub btree: Btree,
    pub level: u8,
    /// The number of the walk's read that first read it.
    #[allow(dead_code)] // not every test needs it
    pub read: usize,
    pub bsets: Vec<(usize, usize)>,
}

/// The nodes among @reads, the offsets a walk of @image read, by the filesystem's node magic.
pub fn nodes(image: &[u8], reads: &[u64]) -> Vec<Node> {
    let sb = cast_plain::<SbHead>(&image[SB_AT..]).unwrap();
    let (magic, block) = (sb.bset_magic(), usize::from(sb.block_size.get()) * SECTOR);
    let mut found: Vec<Node> = Vec::new();
    for (read, &at) in reads.iter().enumerate() {
        let at = at as usize;
        let Ok(node) = BtreeNodeFirstEntry::<Unvalidated>::from_bytes(&image[at..]) else {
            continue;
        };
        if node.magic.get() != magic || found.iter().any(|n| n.at == at) {
            continue;
        }
        let mut end = at + size_of_val(node);
        let mut bsets = vec![(at, end)];
        loop {
            let next = at + (end - at).next_multiple_of(block);
            match image
                .get(next..)
                .map(BtreeNodeEntry::<Unvalidated>::from_bytes)
            {
                Some(Ok(e)) if e.keys.seq == node.keys.seq => {
                    end = next + size_of_val(e);
                    bsets.push((next, end));
                }
                _ => break,
            }
        }
        found.push(Node {
            at,
            btree: node.btree_id(),
            level: node.level(),
            read,
            bsets,
        });
    }
    found
}

/// The bset @bytes of a node, its first or not, its checksum made again, as long as it says it is;
/// None if it says nothing that can be summed: a length past @bytes, a checksum type that needs a
/// key.
pub fn summed(bytes: &[u8], first: bool, offset: usize) -> Option<Vec<u8>> {
    let mut room = vec![0u64; bytes.len().div_ceil(size_of::<u64>())];
    let aligned = bcachefs_kernel::util::vstructs::plain_bytes_mut(&mut room[..]);
    aligned[..bytes.len()].copy_from_slice(bytes);
    let aligned = &aligned[..bytes.len()];
    let offset = offset as u32;
    let (csum, len) = if first {
        let n = BtreeNodeFirstEntry::<Unvalidated>::from_bytes(aligned).ok()?;
        let kind = n.keys.csum_type();
        let csum =
            (!kind.is_encryption()).then(|| csum_vstruct(None, kind, n.keys.nonce(offset), n));
        (csum?, size_of_val(n))
    } else {
        let n = BtreeNodeEntry::<Unvalidated>::from_bytes(aligned).ok()?;
        let kind = n.keys.csum_type();
        let csum =
            (!kind.is_encryption()).then(|| csum_vstruct(None, kind, n.keys.nonce(offset), n));
        (csum?, size_of_val(n))
    };
    let mut out = [csum.lo.get().to_le_bytes(), csum.hi.get().to_le_bytes()].concat();
    out.extend_from_slice(&bytes[size_of::<Csum>()..len]);
    Some(out)
}

fn words(bytes: &[u8]) -> Vec<u64> {
    let words = bytes.as_chunks().0.iter();
    words.map(|w| u64::from_ne_bytes(*w)).collect()
}

/// The keys of the bset @bset of @node, each with its bytes' place in @image.
pub fn keys(image: &[u8], node: &Node, bset: (usize, usize)) -> Vec<(Range<usize>, Bkey)> {
    const WORD: usize = size_of::<u64>();
    let (from, to) = bset;
    let first = BtreeNodeFirstEntry::<Unvalidated>::from_bytes(&image[node.at..]).unwrap();
    let u64s = if from == node.at {
        first.keys.u64s()
    } else {
        let n = BtreeNodeEntry::<Unvalidated>::from_bytes(&image[from..]);
        n.unwrap().keys.u64s()
    };
    // The keys end the bset; each begins with its own length, in a byte.
    let mut at = to - u64s * WORD;
    let mut found = Vec::new();
    while at < to {
        let next = at + usize::from(image[at]) * WORD;
        let words = words(&image[at..next]);
        let key = BkeyP::<Unvalidated>::from_slice(&words).unwrap();
        let key = if key.is_packed() {
            first.format.unpack_key(key.into())
        } else {
            *cast_plain::<Bkey>(plain_bytes(&words[..])).unwrap()
        };
        found.push((at..next, key));
        at = next;
    }
    assert_eq!(at, to, "keys of {} at {from}", name(node));
    found
}

/// The keys of @node that are @gone taken out, the checksums right: nothing on the disk says it.
/// None if it has no such key, or if a bset would then take a block less, which moves what follows.
pub fn keys_gone(
    image: &[u8],
    node: &Node,
    block: usize,
    gone: impl Fn(&Bkey) -> bool,
) -> Option<Vec<Patch>> {
    let mut patches = Vec::new();
    for &(from, to) in &node.bsets {
        let keys = keys(image, node, (from, to));
        let Some(start) = keys.first().map(|(at, _)| at.start) else {
            continue;
        };
        if !keys.iter().any(|(_, key)| gone(key)) {
            continue;
        }
        let mut bytes = image[from..start].to_vec();
        for (at, _) in keys.iter().filter(|(_, key)| !gone(key)) {
            bytes.extend_from_slice(&image[at.clone()]);
        }
        let end = from + bytes.len();
        let blocks = |end: usize| (end - node.at).div_ceil(block);
        if blocks(end) != blocks(to) {
            return None;
        }
        // The length of the keys, before them.
        let length = start - from - size_of::<u16>();
        let left = ((end - start) / size_of::<u64>()) as u16;
        bytes[length..length + size_of::<u16>()].copy_from_slice(&left.to_le_bytes());
        // None: the sum is over what is encrypted, so [`in_the_clear`] makes it.
        let made = summed(&bytes, from == node.at, from - node.at).unwrap_or(bytes);
        assert_eq!(from + made.len(), end);
        patches.push((from as u64, made));
    }
    (!patches.is_empty()).then_some(patches)
}

/// The leaves among @nodes of @btree.
pub fn leaves(nodes: &[Node], btree: Btree) -> impl Iterator<Item = &Node> {
    nodes
        .iter()
        .filter(move |n| n.btree == btree && n.level == 0)
}

/// The first and the last place that a key in @node can have.
#[allow(dead_code)] // not every test needs it
pub fn range_of(image: &[u8], node: &Node) -> (Bpos, Bpos) {
    let first = BtreeNodeFirstEntry::<Unvalidated>::from_bytes(&image[node.at..]).unwrap();
    (first.min_key, first.max_key)
}

/// One extent of the inode @inum gone, its first that can be taken out ([`keys_gone`]) without a bset
/// being empty then: the engine calls that damage, but for the node's first.
pub fn extent_gone(image: &[u8], nodes: &[Node], inum: u64) -> Option<Vec<Patch>> {
    in_the_clear(image, nodes, |image, nodes| {
        let block = block_of(image);
        leaves(nodes, Btree::extents).find_map(|node| {
            let of = node.bsets.iter().flat_map(|bset| keys(image, node, *bset));
            let mut of = of.filter(|(_, key)| key.p.inode == inum && key.size > 0);
            of.find_map(|(_, key)| {
                let gone = |k: &Bkey| (k.p.inode, k.p.offset) == (inum, key.p.offset);
                let emptied = node.bsets.iter().any(|&(from, to)| {
                    let keys = keys(image, node, (from, to));
                    from != node.at && !keys.is_empty() && keys.iter().all(|(_, k)| gone(k))
                });
                if emptied {
                    return None;
                }
                keys_gone(image, node, block, gone)
            })
        })
    })
}

/// The extents of the inode @inum marked as lost by a writer, the checksums right; none if the image's
/// nodes hold none that can be told.
pub fn extents_lost(image: &[u8], nodes: &[Node], inum: u64) -> Vec<Patch> {
    let of = |key: &Bkey| key.p.inode == inum && key.size > 0;
    let lost = in_the_clear(image, nodes, |image, nodes| {
        Some(retyped(image, nodes, Btree::extents, of, BkeyType::error))
    });
    lost.unwrap_or_default()
}

/// The keys of @btree that are @which, made ones of the type @to_type, the checksums right.
pub fn retyped(
    image: &[u8],
    nodes: &[Node],
    btree: Btree,
    which: impl Fn(&Bkey) -> bool,
    to_type: BkeyType,
) -> Vec<Patch> {
    const TYPE: usize = 2;
    let mut patches = Vec::new();
    for node in leaves(nodes, btree) {
        for &(from, to) in &node.bsets {
            let keys = keys(image, node, (from, to));
            let of: Vec<_> = keys.iter().filter(|(_, k)| which(k)).collect();
            if of.is_empty() {
                continue;
            }
            let mut bytes = image[from..to].to_vec();
            for (at, _) in of {
                bytes[at.start - from + TYPE] = to_type.0 as u8;
            }
            let made = summed(&bytes, from == node.at, from - node.at).unwrap_or(bytes);
            patches.push((from as u64, made));
        }
    }
    patches
}

/// A snapshot that no image of the tests has.
#[allow(dead_code)] // not every test needs it
pub const NO_SNAPSHOT: u32 = u32::MAX - 2;

/// The newest of the keys of @btree that are @which with its position changed by @to, the checksums right:
/// it stays between the same two keys. None if there is none, or if its node cannot store that position.
#[allow(dead_code)] // not every test needs it
pub fn moved(
    image: &[u8],
    nodes: &[Node],
    btree: Btree,
    which: impl Fn(&Bkey) -> bool,
    to: impl Fn(&mut Bpos),
) -> Option<Vec<Patch>> {
    in_the_clear(image, nodes, |image, nodes| {
        let bsets = leaves(nodes, btree).flat_map(|n| n.bsets.iter().map(move |b| (n, *b)));
        let of = bsets.flat_map(|(node, bset)| {
            let keys = keys(image, node, bset).into_iter();
            keys.map(move |(at, key)| (node, bset, at, key))
        });
        let (node, (from, end), at, mut key) = of.filter(|(.., key)| which(key)).last()?;
        let mut place = key.p;
        to(&mut place);
        key.p = place;
        let first = BtreeNodeFirstEntry::<Unvalidated>::from_bytes(&image[node.at..]).unwrap();
        let old = words(&image[at.clone()]);
        let head = if BkeyP::<Unvalidated>::from_slice(&old).unwrap().is_packed() {
            plain_bytes(first.format.pack_key(&key)?.as_slice()).to_vec()
        } else {
            plain_bytes(&key).to_vec()
        };
        let mut bytes = image[from..end].to_vec();
        // The first byte is the length, with the value's.
        let after = at.start - from + 1;
        bytes[after..after + head.len() - 1].copy_from_slice(&head[1..]);
        let made = summed(&bytes, from == node.at, from - node.at).unwrap_or(bytes);
        Some(vec![(from as u64, made)])
    })
}

/// What @make makes of @image and its @nodes; those of an encrypted one, whose key must be stored in the
/// clear, decrypted for it, and its patches encrypted again, the checksums right.
fn in_the_clear(
    image: &[u8],
    nodes: &[Node],
    make: impl Fn(&[u8], &[Node]) -> Option<Vec<Patch>>,
) -> Option<Vec<Patch>> {
    let Some(key) = clear_key(image) else {
        return make(image, nodes);
    };
    let mut clear = image.to_vec();
    for node in nodes {
        for &(from, to) in &node.bsets {
            crypt(&key, &mut clear[from..to], from == node.at, from - node.at);
        }
    }
    // Again, as which btree a node is of was encrypted too.
    let reads: Vec<u64> = nodes.iter().map(|n| n.at as u64).collect();
    let nodes = self::nodes(&clear, &reads);
    let mut patches = make(&clear, &nodes)?;
    for (from, bytes) in &mut patches {
        let from = *from as usize;
        let node = nodes.iter().find(|n| n.bsets.iter().any(|b| b.0 == from));
        let at = node.unwrap().at;
        seal(&key, bytes, from == at, from - at);
    }
    Some(patches)
}

/// The key of an encrypted filesystem, if the superblock has it in the clear.
fn clear_key(image: &[u8]) -> Option<Key> {
    let sb = cast_plain::<SbHead>(&image[SB_AT..]).unwrap();
    let sb = &image[SB_AT..][..size_of::<SbHead>() + sb.u64s() * size_of::<u64>()];
    let at = sb.windows(8).position(|w| w == EncryptedKey::MAGIC)?;
    let key = &sb[at..][..size_of::<EncryptedKey>()];
    Some(cast_plain::<EncryptedKey>(key).unwrap().clone().into_key())
}

/// Of the bset @bytes of a node, its first or not: where its own header is, its checksum's type and its
/// nonce.
fn header(bytes: &[u8], first: bool, offset: usize) -> (usize, CsumType, Nonce) {
    let at = if first {
        offset_of!(Head<BtreeNodeFirstEntry>, keys)
    } else {
        offset_of!(Head<BtreeNodeEntry>, keys)
    };
    let head = cast_plain::<Head<Bset>>(&bytes[at..]).unwrap();
    (at, head.csum_type(), head.nonce(offset as u32))
}

/// The bset @bytes decrypted, or encrypted again, as the engine does it.
fn crypt(key: &Key, bytes: &mut [u8], first: bool, offset: usize) {
    const FLAGS: usize = offset_of!(Head<BtreeNodeFirstEntry>, flags);
    let (at, kind, mut nonce) = header(bytes, first, offset);
    assert!(kind.is_encryption());
    if first {
        chacha20(key, nonce, &mut bytes[FLAGS..at]);
        nonce = nonce + ((at - FLAGS) as u32).next_multiple_of(CHACHA_BLOCK_SIZE);
    }
    chacha20(key, nonce, &mut bytes[at + size_of::<Head<Bset>>()..]);
}

/// The decrypted bset @bytes as it is on the disk: encrypted, and with the checksum of that.
fn seal(key: &Key, bytes: &mut [u8], first: bool, offset: usize) {
    crypt(key, bytes, first, offset);
    let (_, kind, mut nonce) = header(bytes, first, offset);
    nonce.d[3] = (nonce.d[3].get() ^ NONCE_POLY).into();
    let mut once = [0; 32];
    chacha20(key, nonce, &mut once);
    let (csum, of) = bytes.split_at_mut(size_of::<Csum>());
    let made = Poly1305::new((&once).into()).compute_unpadded(of);
    let len = kind.bytes().unwrap() as usize;
    csum.fill(0);
    csum[..len].copy_from_slice(&made[..len]);
}

pub fn block_of(image: &[u8]) -> usize {
    let sb = cast_plain::<SbHead>(&image[SB_AT..]).unwrap();
    usize::from(sb.block_size.get()) * SECTOR
}

pub fn name(node: &Node) -> &'static str {
    node.btree.name().unwrap_or("?")
}
