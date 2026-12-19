// SPDX-License-Identifier: GPL-2.0-only
//! Host smoke test (roadmap goal 2): open a bcachefs image file read-only through the engine,
//! from a block source (tools/block-source's `FileSource`), walk every directory from the root
//! (tools/smoke-walk), and copy each entry out to OUTDIR:
//! directories as directories, regular files with the bytes the engine reads, symlinks with their
//! target. Prints one line per entry; `--manifest FILE` writes the tree's manifest as the walk
//! read it (tools/smoke-walk's `Manifest`). scripts/host-smoke.sh compares the copy's manifest
//! with the image's, and with FILE byte for byte. `--passphrase-file FILE` unlocks an encrypted
//! image with the passphrase in FILE (its first line, as `bcachefs format --passphrase_file`).
//! `--by-path` has the engine open IMAGE by its path instead. `--count-reads` puts the source
//! behind a fault source (`fault`) that counts its reads; `--gone-after N` makes that source gone
//! from its read N on. Both print `# source reads: N` at the end, and `, gone` if it went.
//!
//! usage: abfs-host-smoke [--max-bytes N] [--manifest FILE] [--passphrase-file FILE]
//!        [--by-path | --count-reads | --gone-after N] IMAGE OUTDIR

use std::ffi::{CString, OsString};
use std::fs;
use std::io::Write;
use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::Arc;

use abfs_block_source::FileSource;
use abfs_smoke_walk::{Entry, Manifest, NamedSource, Result, Visit};
use bcachefs_kernel::os::block_source::BlockSource;
use bcachefs_kernel::util::prompt::without_line_ending;

mod fault;

use fault::Fault;

const USAGE: &str = "usage: abfs-host-smoke [--max-bytes N] [--manifest FILE] [--passphrase-file FILE] \
[--by-path | --count-reads | --gone-after N] IMAGE OUTDIR";

/// The harness's byte budget: the most file data one run copies out, `--max-bytes` to change it.
/// A property of this test harness, not of the read path (which streams a file of any size): it
/// keeps a run on a hostile image with a huge sparse file from reading for days and filling the
/// disk with the copy. Generous: far more than any test image holds.
const DEFAULT_MAX_BYTES: u64 = 64 << 30;

/// Copies each entry to the same place below @out, at most @budget bytes of file data in all,
/// and records the tree's manifest.
struct CopyOut<'a> {
    out: &'a Path,
    budget: u64,
    copied: u64,
    manifest: Manifest,
}

impl Visit for CopyOut<'_> {
    fn image_fd(&mut self, fd: &str, flags: u32) {
        println!("# image fd {fd}: read-only (flags 0o{flags:o})");
    }

    fn entry(&mut self, rel: &Path, entry: Entry) -> Result<()> {
        let dst = self.out.join(rel);
        let mut file = None;
        match &entry {
            Entry::Dir => {
                println!("d\t-\t{}", rel.display());
                fs::create_dir(&dst).map_err(|e| format!("mkdir {}: {e}", dst.display()))?;
            }
            Entry::File(data) => {
                let size = data.size();
                if size > self.budget - self.copied {
                    return Err(format!(
                        "{}: size {size} is over the harness's byte budget ({} of {} bytes left; --max-bytes)",
                        rel.display(),
                        self.budget - self.copied,
                        self.budget
                    ));
                }
                println!("f\t{size}\t{}", rel.display());
                file = Some(
                    fs::File::create_new(&dst)
                        .map_err(|e| format!("creating {}: {e}", dst.display()))?,
                );
                self.copied += size;
            }
            Entry::Symlink(target) => {
                println!(
                    "l\t{}\t{} -> {}",
                    target.len(),
                    rel.display(),
                    Path::new(target).display()
                );
                std::os::unix::fs::symlink(target, &dst)
                    .map_err(|e| format!("symlink {}: {e}", dst.display()))?;
            }
        }
        self.manifest.record(rel, entry, |piece| match &mut file {
            Some(f) => f
                .write_all(piece)
                .map_err(|e| format!("writing {}: {e}", dst.display())),
            None => Ok(()),
        })
    }
}

fn run(args: &Args) -> Result<()> {
    let out = &args.out;
    if out.exists() {
        return Err(format!("{} exists; give a new directory", out.display()));
    }
    let passphrase = match &args.passphrase_file {
        Some(path) => Some(fs::read(path).map_err(|e| format!("reading {}: {e}", path.display()))?),
        None => None,
    };
    fs::create_dir_all(out).map_err(|e| format!("mkdir {}: {e}", out.display()))?;
    let passphrase = passphrase.as_deref().map(without_line_ending);
    let mut copy = CopyOut {
        out,
        budget: args.budget,
        copied: 0,
        manifest: Manifest::default(),
    };
    match args.open {
        Open::Path => abfs_smoke_walk::read_image(&args.image, passphrase, &mut copy)?,
        Open::Source => {
            let file = FileSource::open(&args.image).map_err(|e| e.to_string())?;
            read_file(
                &args.image,
                file.identity(),
                Arc::new(file),
                passphrase,
                &mut copy,
            )?;
        }
        Open::Fault { gone_after } => {
            let file = FileSource::open(&args.image).map_err(|e| e.to_string())?;
            let identity = file.identity();
            let fault = Arc::new(Fault::new(file, gone_after));
            let read = read_file(&args.image, identity, fault.clone(), passphrase, &mut copy);
            println!(
                "# source reads: {}{}",
                fault.reads(),
                if fault.gone() { ", gone" } else { "" }
            );
            read?;
        }
    }
    match args.manifest.as_deref() {
        Some(path) => fs::write(path, copy.manifest.into_bytes())
            .map_err(|e| format!("writing {}: {e}", path.display())),
        None => Ok(()),
    }
}

/// The image file @image read through @source, a block source on it (the file @identity), named
/// as a path open names a device: by the path's last component.
fn read_file(
    image: &Path,
    identity: (u64, u64),
    source: Arc<dyn BlockSource>,
    passphrase: Option<&[u8]>,
    copy: &mut CopyOut,
) -> Result<()> {
    let name = image.file_name().unwrap_or(image.as_os_str());
    let name = CString::new(name.as_bytes()).map_err(|_| "image path has a NUL".to_string())?;
    abfs_smoke_walk::read_source(&NamedSource { name, source }, identity, passphrase, copy)
}

/// How the engine gets at the image.
enum Open {
    /// Through a `FileSource`
    Source,
    /// By its path, which the engine opens
    Path,
    /// Through a `FileSource` behind a `Fault`, gone from read @gone_after on if given
    Fault { gone_after: Option<u64> },
}

/// What the command line asks for.
struct Args {
    open: Open,
    budget: u64,
    manifest: Option<PathBuf>,
    passphrase_file: Option<PathBuf>,
    image: PathBuf,
    out: PathBuf,
}

/// @open set to @to, unless it was set already: one way of opening per run.
fn set_once(open: &mut Option<Open>, to: Open) -> Option<()> {
    open.replace(to).is_none().then_some(())
}

fn parse_args(mut args: Vec<OsString>) -> Option<Args> {
    let mut budget = DEFAULT_MAX_BYTES;
    let mut manifest = None;
    let mut passphrase_file = None;
    let mut open = None;
    loop {
        let took = match args.first().and_then(|a| a.to_str()) {
            Some("--max-bytes") => {
                budget = args.get(1)?.to_str()?.parse().ok()?;
                2
            }
            Some("--manifest") => {
                manifest = Some(PathBuf::from(args.get(1)?));
                2
            }
            Some("--passphrase-file") => {
                passphrase_file = Some(PathBuf::from(args.get(1)?));
                2
            }
            Some("--by-path") => {
                set_once(&mut open, Open::Path)?;
                1
            }
            Some("--count-reads") => {
                set_once(&mut open, Open::Fault { gone_after: None })?;
                1
            }
            Some("--gone-after") => {
                let after = args.get(1)?.to_str()?.parse().ok()?;
                set_once(
                    &mut open,
                    Open::Fault {
                        gone_after: Some(after),
                    },
                )?;
                2
            }
            _ => break,
        };
        args.drain(..took);
    }
    let [image, out] = <[OsString; 2]>::try_from(args).ok()?;
    let open = open.unwrap_or(Open::Source);
    Some(Args {
        open,
        budget,
        manifest,
        passphrase_file,
        image: image.into(),
        out: out.into(),
    })
}

fn main() -> ExitCode {
    let Some(args) = parse_args(std::env::args_os().skip(1).collect()) else {
        eprintln!("{USAGE}");
        return ExitCode::from(2);
    };

    abfs_smoke_walk::init();

    match run(&args) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("abfs-host-smoke: {e}");
            ExitCode::FAILURE
        }
    }
}
