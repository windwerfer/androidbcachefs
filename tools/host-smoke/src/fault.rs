// SPDX-License-Identifier: GPL-2.0-only
//! A fault source for the harness and its tests: another source's reads, counted, and gone (as an
//! unplugged device is) after as many as it is told.

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

use bcachefs_kernel::os::block_source::{BlockSource, SourceError};

/// @inner's reads, counted; from read number @gone_after on (counting from 0), and for good,
/// `Gone`.
pub struct Fault<S> {
    inner: S,
    gone_after: Option<u64>,
    reads: AtomicU64,
    gone: AtomicBool,
}

impl<S: BlockSource> Fault<S> {
    pub fn new(inner: S, gone_after: Option<u64>) -> Fault<S> {
        Fault { inner, gone_after, reads: AtomicU64::new(0), gone: AtomicBool::new(false) }
    }

    /// The reads asked of it so far, those that failed `Gone` too.
    pub fn reads(&self) -> u64 {
        self.reads.load(Ordering::Relaxed)
    }

    /// Whether it is gone.
    pub fn gone(&self) -> bool {
        self.gone.load(Ordering::Relaxed)
    }
}

impl<S: BlockSource> BlockSource for Fault<S> {
    fn size(&self) -> u64 {
        self.inner.size()
    }

    fn logical_block_size(&self) -> u32 {
        self.inner.logical_block_size()
    }

    fn read_at(&self, offset: u64, buf: &mut [u8]) -> Result<(), SourceError> {
        let n = self.reads.fetch_add(1, Ordering::Relaxed);
        if self.gone() || self.gone_after.is_some_and(|after| n >= after) {
            self.gone.store(true, Ordering::Relaxed);
            return Err(SourceError::Gone);
        }
        self.inner.read_at(offset, buf)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;

    use bcachefs_kernel::c;
    use bcachefs_kernel::os::bio::{Bio, BioSubmit};
    use bcachefs_kernel::os::blkdev::open_source;
    use bcachefs_kernel::os::block_source::{check_range, NamedSource};

    const SIZE: u64 = 1 << 20;

    /// SIZE bytes of zeroes, its reads counted.
    struct Zeroes(AtomicU64);

    impl BlockSource for Zeroes {
        fn size(&self) -> u64 {
            SIZE
        }

        fn logical_block_size(&self) -> u32 {
            512
        }

        fn read_at(&self, offset: u64, buf: &mut [u8]) -> Result<(), SourceError> {
            check_range(SIZE, offset, buf.len())?;
            self.0.fetch_add(1, Ordering::Relaxed);
            buf.fill(0);
            Ok(())
        }
    }

    #[test]
    fn gone_is_sticky() {
        let src = Fault::new(Zeroes(AtomicU64::new(0)), Some(2));
        let mut buf = [1; 512];
        assert_eq!(src.read_at(0, &mut buf), Ok(()));
        assert_eq!(src.read_at(512, &mut buf), Ok(()));
        assert_eq!(src.read_at(1024, &mut buf), Err(SourceError::Gone));
        assert_eq!(src.read_at(0, &mut buf), Err(SourceError::Gone));
        assert_eq!((src.reads(), src.inner.0.load(Ordering::Relaxed)), (4, 2));
        assert!(src.gone());
    }

    /// Bios of @opf at @sector, sent through the engine's submit_bio() to a device opened from a
    /// counting source: the result of each and the reads the source saw.
    fn submit(opf: u32, sector: u64) -> (bool, u64) {
        let fault = Arc::new(Fault::new(Zeroes(AtomicU64::new(0)), None));
        let named = NamedSource { name: c"fault".into(), source: fault.clone() };
        let file = open_source(&named, c::BLK_OPEN_READ).expect("a read-only open of a source");
        let ok = Bio::empty(opf).submit_wait(file.bdev(), sector).is_ok();
        (ok, fault.reads())
    }

    #[test]
    fn flush_done_without_the_source() {
        assert_eq!(submit(c::req_op_REQ_OP_FLUSH, 0), (true, 0));
    }

    #[test]
    fn write_refused_without_the_source() {
        assert_eq!(submit(c::req_op_REQ_OP_WRITE, 0), (false, 0));
        assert_eq!(submit(c::req_op_REQ_OP_WRITE | c::REQ_FUA, 0), (false, 0));
        assert_eq!(submit(c::req_op_REQ_OP_DISCARD, 0), (false, 0));
    }

    /// The engine's own flush is an empty write with REQ_PREFLUSH (fs/journal/write.rs,
    /// fs/init/dev.rs): a write, so a source refuses it (docs/agents/choices.md, g10-s3).
    #[test]
    fn preflush_write_refused_without_the_source() {
        assert_eq!(submit(c::req_op_REQ_OP_WRITE | c::REQ_PREFLUSH, 0), (false, 0));
    }

    #[test]
    fn read_out_of_range_without_the_source() {
        assert_eq!(submit(c::req_op_REQ_OP_READ, (SIZE >> 9) + 1), (false, 0));
        assert_eq!(submit(c::req_op_REQ_OP_READ, u64::MAX), (false, 0));
    }

    #[test]
    fn empty_read_in_range() {
        assert_eq!(submit(c::req_op_REQ_OP_READ, 0), (true, 0));
    }
}
