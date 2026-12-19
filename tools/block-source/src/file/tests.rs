// SPDX-License-Identifier: GPL-2.0-only

use super::*;
use std::os::fd::AsRawFd;
use std::sync::Arc;

use bcachefs_kernel::util::rcu::{DropAnytime, DropAtomic, FreeAnytime, NothingToDetach};

/// A file of its own for one test, in the temporary directory, removed when dropped.
pub(crate) struct Scratch(pub(crate) PathBuf);

impl Scratch {
    pub(crate) fn new(test: &str, bytes: &[u8]) -> Scratch {
        let path =
            std::env::temp_dir().join(format!("abfs-block-source-{}-{test}", std::process::id()));
        fs::write(&path, bytes).expect("writing a scratch file");
        Scratch(path)
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        if let Err(e) = fs::remove_file(&self.0) {
            eprintln!("removing {}: {e}", self.0.display());
        }
    }
}

fn pattern(len: usize) -> Vec<u8> {
    (0..len).map(|i| (i % 251) as u8).collect()
}

#[test]
fn reads_any_range() {
    let bytes = pattern(8192);
    let file = Scratch::new("any-range", &bytes);
    let src = FileSource::open(&file.0).expect("a regular file");
    assert_eq!(src.size(), 8192);
    assert_eq!(src.logical_block_size(), FILE_BLOCK_BYTES);
    let mut buf = vec![0; 1001];
    src.read_at(4093, &mut buf).expect("a read inside");
    assert_eq!(buf, bytes[4093..5094]);
    src.read_at(8192, &mut [])
        .expect("an empty read at the end");
}

#[test]
fn out_of_range() {
    let file = Scratch::new("out-of-range", &pattern(4096));
    let src = FileSource::open(&file.0).expect("a regular file");
    let mut buf = vec![0; 200];
    assert_eq!(
        src.read_at(4000, &mut buf),
        Err(SourceError::OutOfRange {
            offset: 4000,
            len: 200,
            size: 4096
        })
    );
    assert_eq!(
        src.read_at(u64::MAX, &mut buf[..1]),
        Err(SourceError::OutOfRange {
            offset: u64::MAX,
            len: 1,
            size: 4096
        })
    );
}

#[test]
fn short_file() {
    let file = Scratch::new("short", &pattern(4096));
    let src = FileSource::open(&file.0).expect("a regular file");
    // the file shrinks after the source took its size
    File::options()
        .write(true)
        .open(&file.0)
        .and_then(|f| f.set_len(1000))
        .expect("truncating the scratch file");
    let mut buf = vec![0; 4096];
    assert_eq!(
        src.read_at(0, &mut buf),
        Err(SourceError::Io(IoCause::Short { done: 1000 }))
    );
}

#[test]
fn directory_refused() {
    let dir = std::env::temp_dir();
    assert!(matches!(
        FileSource::open(&dir),
        Err(OpenError::NotRegularFile(_))
    ));
}

#[test]
fn dev_null_refused() {
    // looked at, never opened: a device node is refused before the open
    assert!(matches!(
        FileSource::open(Path::new("/dev/null")),
        Err(OpenError::NotRegularFile(_))
    ));
}

#[test]
fn empty_file_refused() {
    let file = Scratch::new("empty", &[]);
    let err = FileSource::open(&file.0)
        .err()
        .expect("an empty file refused");
    let want = SourceError::Geometry {
        size: 0,
        block_size: FILE_BLOCK_BYTES,
    };
    assert!(
        matches!(&err, OpenError::Geometry(_, e) if *e == want),
        "{err}"
    );
    assert!(
        err.to_string()
            .ends_with("bad geometry: 0 bytes in blocks of 512"),
        "{err}"
    );
}

#[test]
fn missing_file() {
    let path =
        std::env::temp_dir().join(format!("abfs-block-source-{}-missing", std::process::id()));
    match FileSource::open(&path) {
        Err(OpenError::Io(_, e)) => assert_eq!(e.kind(), io::ErrorKind::NotFound),
        other => panic!("expected NotFound, got {:?}", other.err()),
    }
}

#[test]
fn identity_and_from_fd() {
    let file = Scratch::new("identity", &pattern(1024));
    let meta = fs::metadata(&file.0).expect("stat of the scratch file");
    let src = FileSource::open(&file.0).expect("a regular file");
    assert_eq!(src.identity(), (meta.dev(), meta.ino()));

    let held = File::open(&file.0).expect("the caller's descriptor");
    let again = FileSource::from_fd(held.as_raw_fd()).expect("the file behind the descriptor");
    assert_eq!(again.identity(), src.identity());
    let mut buf = [0; 16];
    again
        .read_at(100, &mut buf)
        .expect("a read through the reopened file");
    assert_eq!(buf[..], pattern(1024)[100..116]);
}

#[test]
fn frees_as_the_engine_needs() {
    fn frees_anytime<T: ?Sized + FreeAnytime + DropAnytime + DropAtomic + NothingToDetach>() {}
    frees_anytime::<FileSource>();
    let file = Scratch::new("as-dyn", &pattern(FILE_BLOCK_BYTES as usize));
    let src: Arc<dyn BlockSource> = Arc::new(FileSource::open(&file.0).expect("a regular file"));
    assert_eq!(src.size(), u64::from(FILE_BLOCK_BYTES));
}
