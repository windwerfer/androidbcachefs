// SPDX-License-Identifier: GPL-2.0-only
use super::*;

use bcachefs_kernel::format::{Btree, EncryptedKey};
use bcachefs_kernel::init::dev::SbHandle;
use bcachefs_kernel::sb::io::SbResize;

const MIB: u64 = MAX_IO_SIZE as u64;

fn plan(offset: u64, end: u64, block: u64) -> Vec<Piece> {
    pieces(offset, end, block).collect()
}

/// The pieces of @offset..@end cover it exactly, in order, each a whole number of blocks from a
/// block boundary and at most `MAX_IO_SIZE`.
fn check_cover(offset: u64, end: u64, block: u64) {
    let mut pos = offset;
    for p in plan(offset, end, block) {
        assert_eq!(p.start % block, 0, "{p:?}");
        assert_eq!(p.len as u64 % block, 0, "{p:?}");
        assert!(p.len <= MAX_IO_SIZE, "{p:?}");
        assert!(p.take > 0 && p.skip + p.take <= p.len, "{p:?}");
        assert_eq!(p.start + p.skip as u64, pos, "{p:?}");
        pos += p.take as u64;
    }
    assert_eq!(pos, end.max(offset), "{offset}..{end} at blocks of {block}");
}

#[test]
fn an_aligned_read_is_one_piece_of_whole_blocks() {
    assert_eq!(
        plan(4096, 4096 + 100, 4096),
        [Piece {
            start: 4096,
            len: 4096,
            skip: 0,
            take: 100
        }]
    );
}

#[test]
fn an_unaligned_read_starts_on_the_block_before_it() {
    assert_eq!(
        plan(1000, 1100, 512),
        [Piece {
            start: 512,
            len: 1024,
            skip: 488,
            take: 100
        }]
    );
}

#[test]
fn a_read_over_the_largest_io_is_split() {
    assert_eq!(
        plan(3, 2 * MIB + 5, 4096),
        [
            Piece {
                start: 0,
                len: MAX_IO_SIZE,
                skip: 3,
                take: MAX_IO_SIZE - 3
            },
            Piece {
                start: MIB,
                len: MAX_IO_SIZE,
                skip: 0,
                take: MAX_IO_SIZE
            },
            Piece {
                start: 2 * MIB,
                len: 4096,
                skip: 0,
                take: 5
            },
        ]
    );
}

#[test]
fn an_empty_range_reads_nothing() {
    assert_eq!(plan(10, 10, 512), []);
    assert_eq!(plan(10, 5, 512), []);
}

#[test]
fn pieces_cover_any_range() {
    for block in [512, 4096, 65536] {
        for offset in [0, 1, 511, 512, 4095, MIB - 1, MIB, MIB + 1] {
            for len in [0, 1, 511, 4096, MIB - 1, MIB, MIB + 1, 3 * MIB + 7] {
                check_cover(offset, offset + len, block);
            }
        }
    }
}

#[test]
fn pieces_near_the_end_of_the_offsets_do_not_overflow() {
    for block in [512, 4096] {
        for len in [0, 1, 4096, MIB + 1] {
            check_cover(u64::MAX - len, u64::MAX, block);
        }
    }
}

#[test]
fn no_source_is_named_as_such() {
    let err = open_engine(&[], None)
        .err()
        .expect("an empty list opens nothing");
    assert_eq!(err.to_string(), "no block source to open");
    assert!(err.engine_error().is_none());
}

#[test]
fn a_path_with_a_nul_is_refused_before_the_engine() {
    let err = open_engine_path(Path::new("a\0b"), None)
        .err()
        .expect("a NUL in a path opens nothing");
    assert_eq!(err.to_string(), "a\0b: the path has a NUL");
}

/// A superblock with a crypt field, made as format makes one: its key wrapped under a passphrase
/// (@wrapped) with scrypt parameters @n_log, @r_log, @p_log (log2; N = 2 is the cheapest), or in
/// the clear.
fn crypt_sb(wrapped: bool, n_log: u16, r_log: u16, p_log: u16) -> SbHandle {
    let mut sb = SbHandle::default();
    sb.sb_realloc(0).unwrap();
    let u64s = size_of::<SbFieldCrypt>() / size_of::<u64>();
    let crypt = sb.field_resize::<SbFieldCrypt>(u64s as u32).unwrap();
    crypt.set_scrypt_n(n_log);
    crypt.set_scrypt_r(r_log);
    crypt.set_scrypt_p(p_log);
    if !wrapped {
        crypt.key = EncryptedKey::new_unencrypted(Key::default());
    }
    sb
}

fn key_of(sb: Option<&SbHandle>, passphrase: Option<&[u8]>) -> Result<Option<Key>> {
    key_for(
        Path::new("img"),
        sb.and_then(|sb| sb.sb().crypt()),
        passphrase,
    )
}

#[test]
fn an_encrypted_image_without_a_passphrase_is_refused_before_the_open() {
    let sb = crypt_sb(true, 1, 0, 0);
    let err = key_of(Some(&sb), None)
        .err()
        .expect("no key without a passphrase");
    let shown = err.to_string();
    assert!(
        shown.starts_with("opening img: encrypted, and no passphrase was given: no_encryption_key"),
        "{shown}"
    );
    assert!(err.engine_error().is_some());
}

#[test]
fn a_passphrase_derives_the_key() {
    let sb = crypt_sb(true, 1, 0, 0);
    let words = |p: &[u8]| {
        let key = key_of(Some(&sb), Some(p)).unwrap().expect("a key");
        key.key.map(|w| w.get())
    };
    assert_eq!(words(b"pass"), words(b"pass"));
    assert_ne!(words(b"pass"), words(b"other"));
}

#[test]
fn a_failed_derivation_is_the_engines_error() {
    let sb = crypt_sb(true, 0, 0, 0);
    let err = key_of(Some(&sb), Some(b"pass"))
        .err()
        .expect("no scrypt parameters");
    let shown = err.to_string();
    assert!(shown.starts_with("deriving the key of img: "), "{shown}");
    assert!(err.engine_error().is_some());
}

#[test]
fn a_passphrase_for_a_plain_image_is_refused() {
    let err = key_of(None, Some(b"pass"))
        .err()
        .expect("nothing to unlock");
    assert_eq!(
        err.to_string(),
        "img: a passphrase was given, but the image is not encrypted"
    );
    assert!(err.engine_error().is_none());
}

#[test]
fn no_key_is_needed_unencrypted_or_in_the_clear() {
    assert!(key_of(None, None).unwrap().is_none());
    let clear = crypt_sb(false, 0, 0, 0);
    assert!(key_of(Some(&clear), None).unwrap().is_none());
}

#[test]
fn a_passphrase_is_needed_only_for_a_wrapped_key() {
    let wrapped = crypt_sb(true, 1, 0, 0);
    let clear = crypt_sb(false, 0, 0, 0);
    assert!(needs_passphrase(wrapped.sb().crypt()));
    assert!(!needs_passphrase(clear.sb().crypt()));
    assert!(!needs_passphrase(None));
}

/// A source of @bytes zero bytes, in a file of its own under the temporary directory.
fn zeros(name: &str, bytes: u64) -> NamedSource {
    let path = std::env::temp_dir().join(format!("abfs-fs-read-{}-{name}", std::process::id()));
    std::fs::File::create(&path)
        .unwrap()
        .set_len(bytes)
        .unwrap();
    let source = abfs_block_source::FileSource::open(&path).unwrap();
    std::fs::remove_file(&path).unwrap();
    NamedSource {
        name: CString::new(name).unwrap(),
        source: std::sync::Arc::new(source),
    }
}

/// Unregisters the test thread from RCU when dropped, also on a panic: [`init`] registered it,
/// and a thread that exits registered crashes the process (docs/pitfalls.md). Only for the one
/// test that calls [`init`]: the thread that calls it first is the one registered.
struct RcuThread;

impl Drop for RcuThread {
    fn drop(&mut self) {
        bcachefs_kernel::os::sched::linux_thread_exit();
    }
}

#[test]
fn a_device_without_a_superblock_is_refused_before_the_open() {
    init();
    let _rcu = RcuThread;
    let err = open_engine(&[zeros("zeros", 1 << 20)], None)
        .err()
        .expect("no superblock opens nothing");
    let shown = err.to_string();
    assert!(
        shown.starts_with("reading the superblock of zeros: "),
        "{shown}"
    );
    assert!(err.engine_error().is_some());
}

#[test]
fn a_lookup_that_finds_no_entry_is_none_and_other_failures_errors() {
    let dir = SubvolInum {
        subvol: 1,
        inum: 4096,
    };
    let name = OsStr::new("x");
    let inum = SubvolInum {
        subvol: 1,
        inum: 4097,
    };
    assert_eq!(found(Ok(inum), dir, name).unwrap(), Some(inum));
    let none = Errcode::ENOENT_str_hash_lookup.into();
    assert_eq!(found(Err(none), dir, name).unwrap(), None);
    let err = found(Err(Errcode::ENOENT_dirent_target.into()), dir, name)
        .expect_err("an entry whose target is missing");
    let shown = err.to_string();
    assert!(shown.starts_with("lookup of \"x\" in 1:4096: "), "{shown}");
    let logged = err.unnamed().expect("it has a name");
    assert_eq!(logged, shown.replace("\"x\"", "an entry"));
    let nameless = Error::engine("inode 1:4096", Errcode::ENOENT_inode.into());
    assert_eq!(nameless.unnamed(), None);
    assert!(err.engine_error().is_some());
}

#[test]
fn the_whole_journal_is_read_only_of_a_disk_in_use_and_only_a_small_one() {
    assert!(needs_whole_journal(false, WHOLE_JOURNAL_MAX));
    assert!(!needs_whole_journal(false, WHOLE_JOURNAL_MAX + 1));
    assert!(!needs_whole_journal(true, 0));
}

#[test]
fn the_superblock_says_what_state_the_disk_is_in() {
    use bcachefs_kernel::init::passes::RecoveryPass;

    let of = |edit: &dyn Fn(&mut SbHandle)| {
        let mut sb = SbHandle::default();
        sb.sb_realloc(0).unwrap();
        edit(&mut sb);
        Super::of(sb.sb())
    };
    let ext = |sb: &mut SbHandle, required| {
        let u64s = size_of::<SbFieldExt>() / size_of::<u64>();
        let ext = sb.field_resize::<SbFieldExt>(u64s as u32).unwrap();
        ext.recovery_passes_required = required;
    };
    let said = |s: &Super| (s.not_shut_down, s.check_due, s.damage.state());
    let none = State::NothingMet;

    assert_eq!(said(&of(&|_| ())), (false, false, none), "only formatted");
    let used = |sb: &mut SbHandle| sb.sb_mut().set_initialized(true);
    assert_eq!(said(&of(&used)), (true, false, none), "not shut down");
    let shut_down = |sb: &mut SbHandle| {
        sb.sb_mut().set_initialized(true);
        sb.sb_mut().set_clean(true);
    };
    assert_eq!(said(&of(&shut_down)), (false, false, none));
    let due = of(&|sb| ext(sb, RecoveryPass::check_extents.stable().into()));
    assert_eq!(said(&due), (false, true, none));
    let not_due = of(&|sb| ext(sb, Default::default()));
    assert_eq!(said(&not_due), (false, false, none));
    let lost = |sb: &mut SbHandle| {
        let u64s = size_of::<SbFieldExt>() / size_of::<u64>();
        let ext = sb.field_resize::<SbFieldExt>(u64s as u32).unwrap();
        ext.whole_mut().unwrap().btrees_lost_data = Btree::inodes.into();
    };
    for damaged in [
        of(&|sb| sb.sb_mut().set_has_errors(true)),
        of(&|sb| sb.sb_mut().set_has_topology_errors(true)),
        of(&lost),
    ] {
        assert_eq!(said(&damaged), (false, false, State::Damaged));
        assert!(damaged.damage.has(Origin::Recorded) && !damaged.damage.has(Origin::Found));
    }
}

#[test]
fn each_error_of_wrong_data_is_damage_and_no_other() {
    let cause = |e: Errcode| Error::engine("read", e.into()).cause();
    for e in [
        Errcode::data_read_csum_err,
        Errcode::data_read_retry_csum_err,
        Errcode::decompress_lz4,
        Errcode::decompress_zstd_src_len_bad,
        Errcode::ZSTD_error_corruption_detected,
        Errcode::data_read_decompress_err,
        Errcode::extent_poisoned,
        Errcode::key_type_error,
    ] {
        assert_eq!(cause(e), Cause::Damaged, "{e:?}");
    }
    // A btree node's error does not say whether the device failed.
    for e in [
        Errcode::btree_node_read_err_cached,
        Errcode::btree_node_read_error,
        Errcode::btree_node_validate_err_csum,
    ] {
        assert_eq!(cause(e), Cause::Other, "{e:?}");
        assert!(damage::says_node_unreadable(e.into()), "{e:?}");
    }
    for e in [Errcode::data_read_io_err, Errcode::BLK_STS_IOERR] {
        assert_eq!(cause(e), Cause::Other, "{e:?}");
        assert!(!damage::says_node_unreadable(e.into()), "{e:?}");
    }
}

#[test]
fn what_was_wrong_once_is_what_it_is_the_second_time() {
    let wrong = || Error::engine("read", Errcode::data_read_csum_err.into());
    let other = || Error::new("other");
    let gone = || other().met(false, Some((Cause::Gone, SourceError::Gone)));
    let run = |answers: Vec<Result<u8>>| {
        let mut answers = answers.into_iter();
        let read = twice(|| answers.next().unwrap());
        (read.map_err(|e| e.cause()), answers.count())
    };
    assert_eq!(run(vec![Ok(1), Ok(2)]), (Ok(1), 1));
    assert_eq!(run(vec![Err(other()), Ok(2)]), (Err(Cause::Other), 1));
    assert_eq!(run(vec![Err(wrong()), Ok(2)]), (Ok(2), 0));
    let twice_wrong = vec![Err(wrong()), Err(wrong()), Ok(3)];
    assert_eq!(run(twice_wrong), (Err(Cause::Damaged), 1));
    assert_eq!(run(vec![Err(wrong()), Err(gone())]), (Err(Cause::Gone), 0));
}

/// A file that serves its bytes, or while told to with the first of each read inverted.
struct Flipping {
    image: abfs_block_source::FileSource,
    flip: std::sync::atomic::AtomicBool,
}

impl bcachefs_kernel::os::block_source::BlockSource for Flipping {
    fn size(&self) -> u64 {
        self.image.size()
    }

    fn logical_block_size(&self) -> u32 {
        self.image.logical_block_size()
    }

    fn read_at(&self, offset: u64, buf: &mut [u8]) -> std::result::Result<(), SourceError> {
        self.image.read_at(offset, buf)?;
        if self.flip.load(std::sync::atomic::Ordering::Relaxed) {
            buf[0] = !buf[0];
        }
        Ok(())
    }
}

/// What the volume knew before its close, and what the close says, of a node that arrived wrong with
/// nobody looking since.
fn close_after_an_unseen_error(image: &Path) -> (State, Closed) {
    init();
    let source = Arc::new(Flipping {
        image: abfs_block_source::FileSource::open(image).unwrap(),
        flip: false.into(),
    });
    let dev = NamedSource {
        name: CString::new("many.img").unwrap(),
        source: Arc::clone(&source) as Arc<_>,
    };
    let vol = Volume::new(open_engine(&[dev], None).unwrap()).unwrap();
    let before = vol.damage().state();
    source
        .flip
        .store(true, std::sync::atomic::Ordering::Relaxed);
    // Past the volume's own calls, which look after each. The last node of the inodes is not in memory.
    let last = SubvolInum {
        inum: BCACHEFS_ROOT_INO as u64 + 10_000,
        ..vol.root()
    };
    let found = trust::find_inode(vol.engine(), last).is_ok();
    println!("the inode {} was found: {found}", last.inum);
    (before, vol.close())
}

#[test]
#[ignore = "needs an image of scripts/make-test-image.sh; scripts/host-smoke.sh runs it"]
fn damage_nobody_saw_before_the_close_is_told_by_it() {
    let images =
        std::env::var_os("ABFS_APP_IMAGES").expect("ABFS_APP_IMAGES, the images' directory");
    let image = Path::new(&images).join("many/many.img");
    let (tell, told) = std::sync::mpsc::channel();
    // A thread that never ends, as the engine needs it (docs/pitfalls.md).
    std::thread::spawn(move || {
        tell.send(close_after_an_unseen_error(&image)).unwrap();
        loop {
            std::thread::park();
        }
    });
    let (before, closed) = told.recv().expect("an answer");
    assert_eq!(before, State::NothingMet);
    assert!(closed.damage.has(Origin::Found), "{closed:?}");
}
