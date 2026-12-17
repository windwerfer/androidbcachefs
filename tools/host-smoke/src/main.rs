// SPDX-License-Identifier: GPL-2.0-only
//! Host smoke test (roadmap goal 2): open a bcachefs image file read-only through the engine,
//! walk every directory from the root (tools/smoke-walk), and copy each entry out to OUTDIR:
//! directories as directories, regular files with the bytes the engine reads, symlinks with their
//! target. Prints one line per entry; `--manifest FILE` writes the tree's manifest as the walk
//! read it (tools/smoke-walk's `Manifest`). scripts/host-smoke.sh compares the copy's manifest
//! with the image's, and with FILE byte for byte. `--passphrase-file FILE` unlocks an encrypted
//! image with the passphrase in FILE (its first line, as `bcachefs format --passphrase_file`).
//!
//! usage: abfs-host-smoke [--max-bytes N] [--manifest FILE] [--passphrase-file FILE] IMAGE OUTDIR

use std::ffi::OsString;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use abfs_smoke_walk::{Entry, Manifest, Result, Visit};
use bcachefs_kernel::util::prompt::without_line_ending;

const USAGE: &str = "usage: abfs-host-smoke [--max-bytes N] [--manifest FILE] [--passphrase-file FILE] IMAGE OUTDIR";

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
                        rel.display(), self.budget - self.copied, self.budget));
                }
                println!("f\t{size}\t{}", rel.display());
                file = Some(fs::File::create_new(&dst).map_err(|e| format!("creating {}: {e}", dst.display()))?);
                self.copied += size;
            }
            Entry::Symlink(target) => {
                println!("l\t{}\t{} -> {}", target.len(), rel.display(), Path::new(target).display());
                std::os::unix::fs::symlink(target, &dst).map_err(|e| format!("symlink {}: {e}", dst.display()))?;
            }
        }
        self.manifest.record(rel, entry, |piece| match &mut file {
            Some(f) => f.write_all(piece).map_err(|e| format!("writing {}: {e}", dst.display())),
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
    let mut copy = CopyOut { out, budget: args.budget, copied: 0, manifest: Manifest::default() };
    abfs_smoke_walk::read_image(&args.image, passphrase.as_deref().map(without_line_ending), &mut copy)?;
    match args.manifest.as_deref() {
        Some(path) => fs::write(path, copy.manifest.into_bytes()).map_err(|e| format!("writing {}: {e}", path.display())),
        None => Ok(()),
    }
}

/// What the command line asks for.
struct Args {
    budget: u64,
    manifest: Option<PathBuf>,
    passphrase_file: Option<PathBuf>,
    image: PathBuf,
    out: PathBuf,
}

fn parse_args(mut args: Vec<OsString>) -> Option<Args> {
    let mut budget = DEFAULT_MAX_BYTES;
    let mut manifest = None;
    let mut passphrase_file = None;
    loop {
        match args.first().and_then(|a| a.to_str()) {
            Some("--max-bytes") => budget = args.get(1)?.to_str()?.parse().ok()?,
            Some("--manifest") => manifest = Some(PathBuf::from(args.get(1)?)),
            Some("--passphrase-file") => passphrase_file = Some(PathBuf::from(args.get(1)?)),
            _ => break,
        }
        args.drain(..2);
    }
    let [image, out] = <[OsString; 2]>::try_from(args).ok()?;
    Some(Args { budget, manifest, passphrase_file, image: image.into(), out: out.into() })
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
