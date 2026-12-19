// SPDX-License-Identifier: GPL-2.0-only
//! Host smoke test (roadmap goal 2): open a bcachefs image file read-only through the engine,
//! from a block source (tools/block-source's `FileSource`), walk every directory from the root
//! (tools/smoke-walk), and copy each entry out to OUTDIR (made new: it must not exist, its parent
//! must):
//! directories as directories, regular files with the bytes the engine reads, symlinks with their
//! target. Prints one line per entry; `--manifest FILE` writes the tree's manifest as the walk
//! read it (tools/smoke-walk's `Manifest`). scripts/host-smoke.sh compares the copy's manifest
//! with the image's, and with FILE byte for byte. `--passphrase-file FILE` unlocks an encrypted
//! image with the passphrase in FILE (its first line, as `bcachefs format --passphrase_file`).
//! `--by-path` has the engine open IMAGE by its path instead. `--count-reads` puts the source
//! behind a fault source (`fault`) that counts its reads; `--gone-after N` makes that source gone
//! from its read N on. Both print `# source reads: N` at the end, and `, gone` if it went.
//!
//! The command line: [`USAGE`].

use std::ffi::{CString, OsString};
use std::fs;
use std::io::{ErrorKind, Write};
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
    let passphrase = match &args.passphrase_file {
        Some(path) => Some(fs::read(path).map_err(|e| format!("reading {}: {e}", path.display()))?),
        None => None,
    };
    fs::create_dir(out).map_err(|e| match e.kind() {
        ErrorKind::AlreadyExists => format!("{} exists; give a new directory", out.display()),
        _ => format!("mkdir {}: {e}", out.display()),
    })?;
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
fn set_once(open: &mut Option<Open>, to: Open) -> Result<()> {
    match open.replace(to) {
        None => Ok(()),
        Some(_) => Err("--by-path, --count-reads and --gone-after: one of them only".into()),
    }
}

/// The value after option @opt in @args, a path.
fn path_after(args: &[OsString], opt: &str) -> Result<PathBuf> {
    args.get(1)
        .map(PathBuf::from)
        .ok_or_else(|| format!("{opt} needs a file"))
}

/// The value after option @opt in @args, a number.
fn number_after(args: &[OsString], opt: &str) -> Result<u64> {
    args.get(1)
        .and_then(|a| a.to_str())
        .and_then(|a| a.parse().ok())
        .ok_or_else(|| format!("{opt} needs a number"))
}

/// The command line @args (without the program's name), or what is wrong with it.
fn parse_args(mut args: Vec<OsString>) -> Result<Args> {
    let mut budget = DEFAULT_MAX_BYTES;
    let mut manifest = None;
    let mut passphrase_file = None;
    let mut open = None;
    loop {
        let took = match args.first().and_then(|a| a.to_str()) {
            Some(opt @ "--max-bytes") => {
                budget = number_after(&args, opt)?;
                2
            }
            Some(opt @ "--manifest") => {
                manifest = Some(path_after(&args, opt)?);
                2
            }
            Some(opt @ "--passphrase-file") => {
                passphrase_file = Some(path_after(&args, opt)?);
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
            Some(opt @ "--gone-after") => {
                let after = number_after(&args, opt)?;
                set_once(
                    &mut open,
                    Open::Fault {
                        gone_after: Some(after),
                    },
                )?;
                2
            }
            Some(opt) if opt.starts_with("--") => return Err(format!("unknown option {opt}")),
            _ => break,
        };
        args.drain(..took);
    }
    let [image, out] = <[OsString; 2]>::try_from(args)
        .map_err(|_| "needs IMAGE and OUTDIR after the options".to_string())?;
    let open = open.unwrap_or(Open::Source);
    Ok(Args {
        open,
        budget,
        manifest,
        passphrase_file,
        image: image.into(),
        out: out.into(),
    })
}

fn main() -> ExitCode {
    let args = match parse_args(std::env::args_os().skip(1).collect()) {
        Ok(args) => args,
        Err(e) => {
            eprintln!("abfs-host-smoke: {e}\n{USAGE}");
            return ExitCode::from(2);
        }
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

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(args: &[&str]) -> Result<Args> {
        parse_args(args.iter().map(OsString::from).collect())
    }

    fn error(args: &[&str]) -> String {
        parse(args).err().expect("a command line refused")
    }

    #[test]
    fn image_and_outdir() {
        let args = parse(&["img", "out"]).expect("a good command line");
        assert!(matches!(args.open, Open::Source));
        assert_eq!(args.budget, DEFAULT_MAX_BYTES);
        assert_eq!((args.manifest, args.passphrase_file), (None, None));
        assert_eq!((args.image, args.out), ("img".into(), "out".into()));
    }

    #[test]
    fn every_option() {
        let args = parse(&[
            "--max-bytes",
            "7",
            "--manifest",
            "m",
            "--passphrase-file",
            "p",
            "--gone-after",
            "3",
            "img",
            "out",
        ])
        .expect("a good command line");
        assert!(matches!(
            args.open,
            Open::Fault {
                gone_after: Some(3)
            }
        ));
        assert_eq!(args.budget, 7);
        assert_eq!(args.manifest, Some("m".into()));
        assert_eq!(args.passphrase_file, Some("p".into()));
        assert_eq!((args.image, args.out), ("img".into(), "out".into()));
    }

    #[test]
    fn unknown_option_named() {
        assert_eq!(error(&["--typo", "out"]), "unknown option --typo");
        assert_eq!(
            error(&["--by-path", "--typo", "img", "out"]),
            "unknown option --typo"
        );
    }

    #[test]
    fn missing_or_malformed_value_named() {
        assert_eq!(
            error(&["--max-bytes", "lots", "img", "out"]),
            "--max-bytes needs a number"
        );
        assert_eq!(error(&["--max-bytes"]), "--max-bytes needs a number");
        assert_eq!(
            error(&["--gone-after", "-1", "img", "out"]),
            "--gone-after needs a number"
        );
        assert_eq!(error(&["--manifest"]), "--manifest needs a file");
        assert_eq!(
            error(&["--passphrase-file"]),
            "--passphrase-file needs a file"
        );
    }

    #[test]
    fn one_way_of_opening() {
        assert_eq!(
            error(&["--by-path", "--count-reads", "img", "out"]),
            "--by-path, --count-reads and --gone-after: one of them only"
        );
    }

    #[test]
    fn image_and_outdir_needed() {
        assert_eq!(error(&["img"]), "needs IMAGE and OUTDIR after the options");
        assert_eq!(
            error(&["img", "out", "more"]),
            "needs IMAGE and OUTDIR after the options"
        );
    }
}
