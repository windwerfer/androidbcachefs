// SPDX-License-Identifier: GPL-2.0
//! Host smoke test (roadmap goal 2): open a bcachefs image file read-only through the engine,
//! walk every directory from the root (tools/smoke-walk), and copy each entry out to OUTDIR:
//! directories as directories, regular files with the bytes the engine reads, symlinks with their
//! target. scripts/host-smoke.sh compares the copy with the image's manifest. Prints one line per
//! entry.
//!
//! usage: abfs-host-smoke IMAGE OUTDIR

use std::fs;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use abfs_smoke_walk::{Entry, Result, Visit};

/// Copies each entry to the same place below @0.
struct CopyOut<'a>(&'a Path);

impl Visit for CopyOut<'_> {
    fn image_fd(&mut self, fd: &str, flags: u32) {
        println!("# image fd {fd}: read-only (flags 0o{flags:o})");
    }

    fn entry(&mut self, rel: &Path, entry: Entry) -> Result<()> {
        let dst = self.0.join(rel);
        match entry {
            Entry::Dir => {
                println!("d\t-\t{}", rel.display());
                fs::create_dir(&dst).map_err(|e| format!("mkdir {}: {e}", dst.display()))
            }
            Entry::File(data) => {
                println!("f\t{}\t{}", data.len(), rel.display());
                fs::write(&dst, data).map_err(|e| format!("writing {}: {e}", dst.display()))
            }
            Entry::Symlink(target) => {
                println!("l\t{}\t{} -> {}", target.len(), rel.display(), Path::new(target).display());
                std::os::unix::fs::symlink(target, &dst).map_err(|e| format!("symlink {}: {e}", dst.display()))
            }
        }
    }
}

fn run(image: &Path, out: &Path) -> Result<()> {
    if out.exists() {
        return Err(format!("{} exists; give a new directory", out.display()));
    }
    fs::create_dir_all(out).map_err(|e| format!("mkdir {}: {e}", out.display()))?;
    abfs_smoke_walk::read_image(image, &mut CopyOut(out))
}

fn main() -> ExitCode {
    let args: Vec<PathBuf> = std::env::args_os().skip(1).map(PathBuf::from).collect();
    let [image, out] = args.as_slice() else {
        eprintln!("usage: abfs-host-smoke IMAGE OUTDIR");
        return ExitCode::from(2);
    };

    abfs_smoke_walk::init();

    match run(image, out) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("abfs-host-smoke: {e}");
            ExitCode::FAILURE
        }
    }
}
