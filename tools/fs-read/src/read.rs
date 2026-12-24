// SPDX-License-Identifier: GPL-2.0-only
//! A file's data, read through the engine's public API. Mirrors the CLI's `read()` in
//! bcachefs-tools/src/wrappers/io.rs (at 66f0d49): the read path runs on one of the engine's
//! tasks and the caller waits for it. A task that ends without a result is an error here. A copy,
//! not a reuse: docs/gaps.md G20 holds the fix.

use bcachefs_kernel::c;
use bcachefs_kernel::data::extents::ReadFlags;
use bcachefs_kernel::data::read::{self, Rbio};
use bcachefs_kernel::fs::Fs;
use bcachefs_kernel::os::bio::{BioBox, BioSubmit, Buffer};
use bcachefs_kernel::os::workqueue::Queue;
use bcachefs_kernel::posix::{inode::InodeUnpacked, inode_opts};
use bcachefs_kernel::snapshots::subvolume::SubvolInum;
use bcachefs_kernel::util::sleep::Sleep;
use bcachefs_kernel::util::task::{Join, WaitSync, waiter};

use crate::Error;

/// The largest piece read at once: the CLI's `MAX_IO_SIZE`.
pub const MAX_IO_SIZE: usize = 1 << 20;

/// @buf filled from @offset (a multiple of the block size) of @inum, whose inode is @inode: all
/// of it, holes and what is past the data as zeroes. The error keeps the engine's.
pub fn read(
    fs: &Fs,
    inum: SubvolInum,
    offset: u64,
    inode: &InodeUnpacked,
    buf: &mut [u8],
) -> crate::Result<()> {
    let what = format!(
        "reading {} bytes at {offset} of {}:{}",
        buf.len(),
        inum.subvol,
        inum.inum
    );
    let subvol = inum.subvol;
    let opts = inode_opts::get_inode(fs, inode);
    let mut bio = BioBox::new(Buffer::nr_vecs(&&mut *buf), c::req_op_REQ_OP_READ, |b| {
        let into = &mut *buf;
        Rbio::new(
            opts,
            subvol,
            None,
            b.init_from(move |bio| Ok(Buffer::fill(bio, into))),
        )
    })
    .map_err(|e| Error::engine(what.as_str(), e))?;
    bio.bio_mut().set_opf(c::req_op_REQ_OP_READ | c::REQ_SYNC);
    bio.bio_mut().set_sector(offset >> 9);

    let flags = ReadFlags::retry_if_stale | ReadFlags::may_promote | ReadFlags::user_mapped;
    let mut join = Join::new();
    let wait = join
        .spawn(
            Queue::system_dfl(),
            fs.tasks(),
            move || async move { read::read(fs, bio.erased(), inum, flags).await },
            waiter::Sync::current(),
        )
        .map_err(|e| Error::engine(what.as_str(), e.into()))?;
    match wait.wait_sync(Sleep::UNINTERRUPTIBLE) {
        Some(result) => result.map_err(|e| Error::engine(what, e)),
        None => Err(Error::new(format!(
            "{what}: the engine's read task ended without a result"
        ))),
    }
}
