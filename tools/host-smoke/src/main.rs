// SPDX-License-Identifier: GPL-2.0
//! Host smoke test (roadmap goal 2): open a bcachefs image file read-only through the engine,
//! walk every directory from the root (tools/smoke-walk), and copy each entry out to OUTDIR:
//! directories as directories, regular files with the bytes the engine reads, symlinks with their
//! target. scripts/host-smoke.sh compares the copy with the image's manifest. Prints one line per
//! entry.
//!
//! usage: abfs-host-smoke [--max-bytes N] IMAGE OUTDIR

use std::ffi::OsString;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use abfs_smoke_walk::{Entry, Result, Visit};

const USAGE: &str = "usage: abfs-host-smoke [--max-bytes N] IMAGE OUTDIR";

/// The harness's byte budget: the most file data one run copies out, `--max-bytes` to change it.
/// A property of this test harness, not of the read path (which streams a file of any size): it
/// keeps a run on a hostile image with a huge sparse file from reading for days and filling the
/// disk with the copy. Generous: far more than any test image holds.
const DEFAULT_MAX_BYTES: u64 = 64 << 30;

/// Copies each entry to the same place below @out, at most @budget bytes of file data in all.
struct CopyOut<'a> {
    out: &'a Path,
    budget: u64,
    copied: u64,
}

impl Visit for CopyOut<'_> {
    fn image_fd(&mut self, fd: &str, flags: u32) {
        println!("# image fd {fd}: read-only (flags 0o{flags:o})");
    }

    fn entry(&mut self, rel: &Path, entry: Entry) -> Result<()> {
        let dst = self.out.join(rel);
        match entry {
            Entry::Dir => {
                println!("d\t-\t{}", rel.display());
                fs::create_dir(&dst).map_err(|e| format!("mkdir {}: {e}", dst.display()))
            }
            Entry::File(data) => {
                let size = data.size();
                if size > self.budget - self.copied {
                    return Err(format!(
                        "{}: size {size} is over the harness's byte budget ({} of {} bytes left; --max-bytes)",
                        rel.display(), self.budget - self.copied, self.budget));
                }
                println!("f\t{size}\t{}", rel.display());
                let mut file = fs::File::create_new(&dst).map_err(|e| format!("creating {}: {e}", dst.display()))?;
                while let Some(piece) = data.next_chunk()? {
                    file.write_all(piece).map_err(|e| format!("writing {}: {e}", dst.display()))?;
                }
                self.copied += size;
                Ok(())
            }
            Entry::Symlink(target) => {
                println!("l\t{}\t{} -> {}", target.len(), rel.display(), Path::new(target).display());
                std::os::unix::fs::symlink(target, &dst).map_err(|e| format!("symlink {}: {e}", dst.display()))
            }
        }
    }
}

fn run(image: &Path, out: &Path, budget: u64) -> Result<()> {
    if out.exists() {
        return Err(format!("{} exists; give a new directory", out.display()));
    }
    fs::create_dir_all(out).map_err(|e| format!("mkdir {}: {e}", out.display()))?;
    abfs_smoke_walk::read_image(image, &mut CopyOut { out, budget, copied: 0 })
}

/// The byte budget, the image and the output directory, from the command line.
fn parse_args(mut args: Vec<OsString>) -> Option<(u64, PathBuf, PathBuf)> {
    let mut budget = DEFAULT_MAX_BYTES;
    if args.first().is_some_and(|a| a == "--max-bytes") {
        budget = args.get(1)?.to_str()?.parse().ok()?;
        args.drain(..2);
    }
    let [image, out] = <[OsString; 2]>::try_from(args).ok()?;
    Some((budget, image.into(), out.into()))
}

fn main() -> ExitCode {
    let Some((budget, image, out)) = parse_args(std::env::args_os().skip(1).collect()) else {
        eprintln!("{USAGE}");
        return ExitCode::from(2);
    };

    abfs_smoke_walk::init();

    match run(&image, &out, budget) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("abfs-host-smoke: {e}");
            ExitCode::FAILURE
        }
    }
}
