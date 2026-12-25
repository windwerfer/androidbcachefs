// SPDX-License-Identifier: GPL-2.0-only
//! The app's calls (`abfs_app::api`) on the test images of scripts/make-test-image.sh, through a
//! `FileSource` and through `UsbDisk<UsbSim>` at 512- and 4096-byte blocks: the root's row, every
//! entry of the tree the smoke image was made from by its rows and its bytes, the symlink shown as
//! its target, a write mode refused, every document below each of its directories and nothing
//! else (`is_child`), ids that are not ours not found, a USB device unplugged mid-
//! read (the volume gone, its root removed, its open handle failing for good), the smoke image
//! closed and opened again as a replugged stick (a handle of the first open `Gone`, the same id
//! opened and read anew, unknown and released handles refused), the encrypted image as a locked
//! root, a closed volume's documents not found, the encrypted image with its key in the clear opened and read
//! whole, the links image's symlinks to directories as their targets, and the debug build's image
//! root (E11) opened by name. One test:
//! the registry is the process's. Ignored unless run with `--ignored`, as it needs the images:
//! scripts/host-smoke.sh makes them and runs this with `ABFS_APP_IMAGES` set to their directory.

use std::collections::BTreeMap;
use std::ffi::CString;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use abfs_app::api;
use abfs_app::error::Kind;
use abfs_app::mime;
use abfs_app::rows::{Table, Value};
use abfs_block_source::FileSource;
use abfs_block_source::usb::disk::UsbDisk;
use abfs_fs_read::NamedSource;
use abfs_usb_sim::{Fault, SimHandle, UsbSim, When};
use bcachefs_kernel::os::block_source::{Aligned, BlockSource};

/// The smoke image's UUID (scripts/make-test-image.sh `--uuid`) as a root id.
const SMOKE_ROOT: &str = "8a3c1e52-6b0d-4c3f-9f1e-0123456789ab";
const SMOKE_LABEL: &str = "abfs-smoke";

/// The size a provider's proxy reads in: Android's appfuse asks for at most 128 KiB (not
/// measured here; any size is right).
const READ_SIZE: usize = 128 * 1024;

fn named(name: &str, source: Arc<dyn BlockSource>) -> NamedSource {
    NamedSource {
        name: CString::new(name).unwrap(),
        source,
    }
}

fn usb(image: &Path, block_size: u32) -> (NamedSource, SimHandle) {
    let sim = UsbSim::open(image, block_size).unwrap();
    let handle = sim.handle();
    let disk = UsbDisk::open(sim, "usb:sim").unwrap();
    (
        named("usb:sim", Arc::new(Aligned::new(disk).unwrap())),
        handle,
    )
}

/// A document's row by column name.
fn rows(t: &Table) -> Vec<BTreeMap<String, Value>> {
    t.rows
        .iter()
        .map(|r| t.columns.iter().cloned().zip(r.iter().cloned()).collect())
        .collect()
}

fn text(row: &BTreeMap<String, Value>, column: &str) -> String {
    match &row[column] {
        Value::Str(s) => s.clone(),
        v => panic!("{column}: {v:?}"),
    }
}

/// The document open as @handle read whole, @size bytes long; a read past its end is empty.
fn read_handle(id: &str, handle: u64, size: u64) -> Vec<u8> {
    let mut data = Vec::new();
    loop {
        let piece =
            api::read(handle, data.len() as u64, READ_SIZE).unwrap_or_else(|e| panic!("{id}: {e}"));
        if piece.is_empty() {
            break;
        }
        data.extend_from_slice(&piece);
    }
    assert_eq!(data.len() as u64, size, "{id}: size");
    let past = api::read(handle, size + 10, 10).unwrap_or_else(|e| panic!("{id}: {e}"));
    assert!(past.is_empty(), "{id}: read past the end");
    data
}

/// The file @id read whole through `open`, `read` and `release`; its handle refused once
/// released.
fn read_whole(id: &str) -> Vec<u8> {
    let opened = api::open(id.to_string(), "r").unwrap_or_else(|e| panic!("{id}: {e}"));
    let data = read_handle(id, opened.handle, opened.size);
    api::release(opened.handle).unwrap_or_else(|e| panic!("{id}: {e}"));
    let e = api::read(opened.handle, 0, 1).expect_err("a released handle");
    assert_eq!(e.kind, Kind::NotFound, "{id}: {e}");
    let e = api::release(opened.handle).expect_err("released twice");
    assert_eq!(e.kind, Kind::NotFound, "{id}: {e}");
    data
}

/// Whether the provider shows @path of the tree: a directory or a regular file, or a symlink to
/// one by a relative target that stays inside @tree.
fn shown(tree: &Path, path: &Path) -> Option<fs::Metadata> {
    let meta = fs::symlink_metadata(path).ok()?;
    if meta.file_type().is_symlink() {
        let target = fs::read_link(path).ok()?;
        let resolved = fs::canonicalize(path).ok()?;
        let inside = target.is_relative() && resolved.starts_with(fs::canonicalize(tree).ok()?);
        return inside.then(|| fs::metadata(path).ok()).flatten();
    }
    (meta.is_dir() || meta.is_file()).then_some(meta)
}

fn is_child(parent: &str, id: &str) -> bool {
    api::is_child(parent.to_string(), id.to_string()).unwrap_or_else(|e| panic!("{e}"))
}

/// Whether @path is a symlink the provider shows as a directory: its row carries the target
/// directory's id under the link's name (owner, Q2 = a), checked by its children here and by its
/// id in [`check_links`], not walked again (it may lead to a directory above it).
fn link_to_dir(path: &Path, meta: &fs::Metadata) -> bool {
    meta.is_dir() && fs::symlink_metadata(path).unwrap().file_type().is_symlink()
}

/// The names @tree's directory @dir shows, sorted.
fn shown_names(tree: &Path, dir: &Path) -> Vec<String> {
    let mut names: Vec<String> = fs::read_dir(dir)
        .unwrap()
        .filter_map(|e| {
            let e = e.unwrap();
            shown(tree, &e.path()).map(|_| e.file_name().into_string().unwrap())
        })
        .collect();
    names.sort();
    names
}

/// The directory @id against @dir of @tree, recursively, @above the ids of the directories that
/// hold it; the number of documents.
fn check_dir(id: &str, above: &[String], tree: &Path, dir: &Path) -> usize {
    let table = api::children(id.to_string(), None).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(table.warning, None, "{id}: sound");
    let listed = rows(&table);
    let mut want: Vec<(String, fs::Metadata)> = fs::read_dir(dir)
        .unwrap()
        .filter_map(|e| {
            let e = e.unwrap();
            let name = e.file_name().into_string().unwrap();
            shown(tree, &e.path()).map(|m| (name, m))
        })
        .collect();
    want.sort_by(|a, b| a.0.cmp(&b.0));
    let names: Vec<String> = listed.iter().map(|r| text(r, "_display_name")).collect();
    let want_names: Vec<&String> = want.iter().map(|(n, _)| n).collect();
    assert_eq!(
        names.iter().collect::<Vec<_>>(),
        want_names,
        "{}",
        dir.display()
    );
    let mut count = 0;
    let mut ancestors = above.to_vec();
    ancestors.push(id.to_string());
    let siblings: Vec<String> = listed
        .iter()
        .zip(&want)
        .filter(|(_, (name, meta))| !link_to_dir(&dir.join(name), meta))
        .map(|(r, _)| text(r, "document_id"))
        .collect();
    for (row, (name, meta)) in listed.iter().zip(&want) {
        count += 1;
        let child = text(row, "document_id");
        if link_to_dir(&dir.join(name), meta) {
            assert_eq!(text(row, "mime_type"), mime::DIR, "{name}");
            assert_eq!(row["_size"], Value::Null, "{name}");
            assert_eq!(row["flags"], Value::Long(0), "{name}: flags");
            let names: Vec<String> = rows(&api::children(child, None).unwrap())
                .iter()
                .map(|r| text(r, "_display_name"))
                .collect();
            let target = fs::canonicalize(dir.join(name)).unwrap();
            assert_eq!(
                names,
                shown_names(tree, &target),
                "{name}: its target's children"
            );
            continue;
        }
        for a in &ancestors {
            assert!(is_child(a, &child), "{name}: below {a}");
            assert!(!is_child(&child, a), "{name}: {a} not below it");
        }
        assert!(is_child(&child, &child), "{name}: itself");
        for other in siblings.iter().filter(|o| **o != child) {
            assert!(
                !is_child(other, &child),
                "{name}: not below its sibling {other}"
            );
        }
        let again = rows(&api::document(child.clone(), None).unwrap());
        assert_eq!(
            again,
            std::slice::from_ref(row),
            "{name}: document equals its listing"
        );
        assert_eq!(row["flags"], Value::Long(0), "{name}: flags");
        if meta.is_dir() {
            assert_eq!(text(row, "mime_type"), mime::DIR, "{name}");
            assert_eq!(row["_size"], Value::Null, "{name}");
            count += check_dir(&child, &ancestors, tree, &dir.join(name));
        } else {
            // A directory's mtime is not compared: format makes lost+found itself.
            let mtime = meta.modified().unwrap();
            let ms = mtime
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_millis() as i64;
            assert_eq!(row["last_modified"], Value::Long(ms), "{name}: mtime");
            assert_eq!(text(row, "mime_type"), mime::of_name(name), "{name}");
            assert_eq!(row["_size"], Value::Long(meta.len() as i64), "{name}");
            let data = read_whole(&child);
            assert!(data == fs::read(dir.join(name)).unwrap(), "{name}: bytes");
            let e = api::open(child.clone(), "w").expect_err("mode w");
            assert_eq!(e.kind, Kind::Unsupported, "{name}: {e}");
            let e = api::children(child, None).expect_err("children of a file");
            assert_eq!(e.kind, Kind::NotADirectory, "{name}: {e}");
        }
    }
    count
}

/// The smoke image on @dev, named @device: every call against @tree; closed.
fn check_smoke(device: &str, dev: NamedSource, tree: &Path) {
    let root = api::open_source(dev, device.to_string()).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(root, SMOKE_ROOT);
    // The open before this one failed (below, on the second and later calls): an open clears it.
    assert!(!api::status().contains("Last failure"), "{}", api::status());
    let roots = rows(&api::roots(None).unwrap());
    assert_eq!(roots.len(), 1, "{device}: one root");
    assert_eq!(text(&roots[0], "title"), SMOKE_LABEL);
    assert_eq!(text(&roots[0], "summary"), device);
    assert_eq!(
        roots[0]["flags"],
        Value::Long(18),
        "FLAG_LOCAL_ONLY | FLAG_SUPPORTS_IS_CHILD only"
    );
    let root_doc = text(&roots[0], "document_id");
    let doc = rows(&api::document(root_doc.clone(), None).unwrap());
    assert_eq!(text(&doc[0], "mime_type"), mime::DIR);
    assert_eq!(text(&doc[0], "_display_name"), SMOKE_LABEL);

    let docs = check_dir(&root_doc, &[], tree, tree);
    let some_doc = text(
        &rows(&api::children(root_doc.clone(), None).unwrap())[0],
        "document_id",
    );

    for bad in [
        "".to_string(),
        "x".into(),
        format!("{SMOKE_ROOT}:1"),
        format!("{SMOKE_ROOT}:1:1099511627776"),
        "00000000-0000-0000-0000-000000000000:1:4096".into(),
    ] {
        let e = api::document(bad.clone(), None).expect_err(&bad);
        assert_eq!(e.kind, Kind::NotFound, "{bad:?}: {e}");
        assert!(!is_child(&root_doc, &bad), "{bad:?} below the root");
        assert!(!is_child(&bad, &some_doc), "{some_doc} below {bad:?}");
    }
    // An inode of this volume never listed is below nothing, not even the root.
    assert!(!is_child(
        &root_doc,
        &format!("{SMOKE_ROOT}:1:1099511627776")
    ));
    let e = api::open_source(
        named(
            "again",
            Arc::new(FileSource::open(&tree.join("../smoke.img")).unwrap()),
        ),
        "again".into(),
    )
    .expect_err("the same filesystem twice");
    assert_eq!(e.kind, Kind::Unsupported, "{e}");
    assert!(api::status().contains("Last failure"), "{}", api::status());

    api::close(root.clone()).unwrap();
    assert!(api::roots(None).unwrap().rows.is_empty(), "closed");
    let e = api::document(root_doc.clone(), None).expect_err("a closed volume");
    assert_eq!(e.kind, Kind::NotFound, "{e}");
    assert!(!is_child(&root_doc, &some_doc), "a closed volume");
    assert!(!is_child(&root_doc, &root_doc), "a closed volume's root");
    let e = api::close(root).expect_err("closed twice");
    assert_eq!(e.kind, Kind::NotFound, "{e}");
    println!("image: {device}: ok: {docs} documents");
}

/// The stick unplugged before a read: the read is `Gone`, the volume's root goes, its
/// documents are gone, and it still closes.
fn check_unplugged(image: &Path) {
    let (dev, handle) = usb(image, 512);
    let root = api::open_source(dev, "usb:unplugged".into()).unwrap();
    let root_doc = text(&rows(&api::roots(None).unwrap())[0], "document_id");
    let big = rows(&api::children(root_doc.clone(), None).unwrap())
        .into_iter()
        .find(|r| text(r, "_display_name") == "large-5m.bin")
        .map(|r| text(&r, "document_id"))
        .expect("large-5m.bin listed");
    let opened = api::open(big.clone(), "r").unwrap_or_else(|e| panic!("{e}"));
    handle.schedule(When::Cbw(handle.commands().len() as u64), Fault::Gone);
    let e = api::read(opened.handle, 3 << 20, 4096).expect_err("a read after the unplug");
    assert_eq!(e.kind, Kind::Gone, "{e}");
    assert!(handle.gone());
    assert!(
        api::roots(None).unwrap().rows.is_empty(),
        "a gone root is not listed"
    );
    assert!(!is_child(&root_doc, &big), "a gone volume");
    let e = api::open(big, "r").expect_err("a gone volume");
    assert_eq!(e.kind, Kind::Gone, "{e}");
    assert!(api::status().contains("gone"), "{}", api::status());
    api::close(root).unwrap();
    let e = api::read(opened.handle, 0, 4096).expect_err("a closed volume's handle");
    assert_eq!(e.kind, Kind::Gone, "{e}");
    api::release(opened.handle).unwrap();
    println!("image: unplugged: ok");
}

/// The smoke image of @smoke (its tree @tree) opened, closed and opened again, as a stick
/// replugged: a handle of the first open fails for good with an IO error (`Gone`), the same
/// document id opens again and reads the tree's bytes, and handles not open are refused.
fn check_reopen(smoke: &Path, tree: &Path) {
    let open = || {
        api::open_source(
            named("smoke.img", Arc::new(FileSource::open(smoke).unwrap())),
            "smoke.img".into(),
        )
        .unwrap_or_else(|e| panic!("{e}"))
    };
    let root = open();
    let root_doc = text(&rows(&api::roots(None).unwrap())[0], "document_id");
    let (name, file) = rows(&api::children(root_doc.clone(), None).unwrap())
        .into_iter()
        .find(|r| text(r, "mime_type") != mime::DIR)
        .map(|r| (text(&r, "_display_name"), text(&r, "document_id")))
        .expect("a regular file in the root");
    let bytes = fs::read(tree.join(&name)).unwrap();
    let first = api::open(file.clone(), "r").unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(read_handle(&file, first.handle, first.size), bytes);
    api::close(root).unwrap();

    let again = open();
    assert_eq!(again, SMOKE_ROOT, "the same root id");
    let e = api::read(first.handle, 0, 1).expect_err("a handle of the first open");
    assert_eq!(e.kind, Kind::Gone, "{e}");
    assert!(e.msg.contains("open the document again"), "{e}");
    let second = api::open(file.clone(), "r").unwrap_or_else(|e| panic!("{e}"));
    assert_ne!(second.handle, first.handle, "a new handle");
    assert_eq!(read_handle(&file, second.handle, second.size), bytes);
    assert_eq!(read_whole(&file), bytes, "the same id, a third handle");
    for unknown in [0, u64::MAX] {
        let e = api::read(unknown, 0, 1).expect_err("a handle never opened");
        assert_eq!(e.kind, Kind::NotFound, "{unknown}: {e}");
        let e = api::release(unknown).expect_err("a handle never opened");
        assert_eq!(e.kind, Kind::NotFound, "{unknown}: {e}");
    }
    api::release(first.handle).unwrap();
    api::release(second.handle).unwrap();
    let e = api::read(second.handle, 0, 1).expect_err("a released handle");
    assert_eq!(e.kind, Kind::NotFound, "{e}");
    api::close(again).unwrap();
    println!("image: reopen: ok");
}

/// The row of @path (`/`-separated names) below the directory @dir, by listing each directory.
fn row_at(dir: &str, path: &str) -> BTreeMap<String, Value> {
    let mut at = dir.to_string();
    let mut row = None;
    for name in path.split('/') {
        let found = rows(&api::children(at.clone(), None).unwrap_or_else(|e| panic!("{e}")))
            .into_iter()
            .find(|r| text(r, "_display_name") == name)
            .unwrap_or_else(|| panic!("{path}: {name} not listed"));
        at = text(&found, "document_id");
        row = Some(found);
    }
    row.unwrap()
}

/// The links image (scripts/make-test-image.sh `--kind links`, its tree @tree): the whole tree as
/// the smoke image's, and each symlink to a directory as its target's id under its own name
/// (owner, Q2 = a), below the target's directories and not the link's; the rest left out.
fn check_links(image: &Path, tree: &Path) {
    let root = api::open_source(
        named("links.img", Arc::new(FileSource::open(image).unwrap())),
        "links".into(),
    )
    .unwrap_or_else(|e| panic!("{e}"));
    let root_doc = text(&rows(&api::roots(None).unwrap())[0], "document_id");
    let docs = check_dir(&root_doc, &[], tree, tree);
    let id = |path: &str| text(&row_at(&root_doc, path), "document_id");
    let links = id("links");
    let listed: Vec<String> = rows(&api::children(links.clone(), None).unwrap())
        .iter()
        .map(|r| text(r, "_display_name"))
        .collect();
    assert_eq!(
        listed,
        ["chain", "chain2", "dir", "up"],
        "the rest left out"
    );
    for (link, target) in [
        ("links/dir", id("nested")),
        ("links/chain", id("nested/level1")),
        ("links/chain2", id("nested/level1")),
        ("links/up", root_doc.clone()),
    ] {
        let row = row_at(&root_doc, link);
        assert_eq!(text(&row, "document_id"), target, "{link}: its target's id");
        assert_eq!(
            text(&row, "_display_name"),
            link.rsplit('/').next().unwrap()
        );
        assert_eq!(text(&row, "mime_type"), mime::DIR, "{link}");
        assert!(is_child(&root_doc, &target), "{link}: below the root");
    }
    // Through the links, the target's entries: the same documents as by their own path.
    assert_eq!(id("links/chain2/mid.txt"), id("nested/level1/mid.txt"));
    assert_eq!(id("links/dir/level1/level2"), id("nested/level1/level2"));
    assert_eq!(id("links/up/links/dir"), id("nested"));
    // Below the target's directories, not the link's (documents-provider.md, *Trees*).
    let mid = id("links/chain/mid.txt");
    assert!(is_child(&id("nested"), &mid) && is_child(&id("links/chain"), &mid));
    assert!(
        !is_child(&links, &id("links/dir")),
        "nested is not below links"
    );
    assert!(!is_child(&links, &mid), "mid.txt is not below links");
    // The target's own row keeps the target's name: one directory under two names.
    let own = rows(&api::document(id("links/dir"), None).unwrap());
    assert_eq!(text(&own[0], "_display_name"), "nested");
    api::close(root).unwrap();
    println!("image: links: ok: {docs} documents");
}

/// The encrypted image: a locked root with no children, nothing else.
fn check_locked(image: &Path) {
    let root = api::open_source(
        named("encrypted.img", Arc::new(FileSource::open(image).unwrap())),
        "encrypted".into(),
    )
    .unwrap_or_else(|e| panic!("{e}"));
    let roots = rows(&api::roots(None).unwrap());
    assert!(text(&roots[0], "summary").contains("locked"), "{roots:?}");
    let root_doc = text(&roots[0], "document_id");
    assert!(
        api::children(root_doc.clone(), None)
            .unwrap()
            .rows
            .is_empty()
    );
    let doc = rows(&api::document(root_doc.clone(), None).unwrap());
    assert_eq!(doc[0]["last_modified"], Value::Null);
    let inside = root_doc.replace(":4096", ":4097");
    assert!(is_child(&root_doc, &root_doc), "a locked root is itself");
    assert!(
        !is_child(&root_doc, &inside),
        "nothing is below a locked root"
    );
    let e = api::document(inside, None).expect_err("inside a locked volume");
    assert_eq!(e.kind, Kind::KeyNeeded, "{e}");
    api::close(root).unwrap();
    println!("image: locked: ok");
}

/// The encrypted image before its passphrase was set, its key in the clear: opened, not locked,
/// and every entry of @tree read as on the smoke image.
fn check_clear_key(image: &Path, tree: &Path) {
    let root = api::open_source(
        named("clear-key.img", Arc::new(FileSource::open(image).unwrap())),
        "clear-key".into(),
    )
    .unwrap_or_else(|e| panic!("{e}"));
    let roots = rows(&api::roots(None).unwrap());
    assert_eq!(text(&roots[0], "summary"), "clear-key", "not locked");
    let docs = check_dir(&text(&roots[0], "document_id"), &[], tree, tree);
    api::close(root).unwrap();
    println!("image: clear-key: ok: {docs} documents");
}

fn images() -> PathBuf {
    if let Some(dir) = std::env::var_os("ABFS_APP_IMAGES") {
        return dir.into();
    }
    let abfs = std::env::var_os("ABFS").unwrap_or_else(|| "/var/tmp/abfs".into());
    Path::new(&abfs).join("images")
}

#[test]
#[ignore = "needs the images of scripts/make-test-image.sh (scripts/host-smoke.sh runs it)"]
fn image() {
    let dir = images();
    let smoke = dir.join("smoke/smoke.img");
    let tree = dir.join("smoke/tree");
    let encrypted = dir.join("encrypted/encrypted.img");
    let clear_key = dir.join("encrypted/clear-key.img");
    let links = dir.join("links/links.img");
    assert!(
        smoke.is_file()
            && tree.is_dir()
            && encrypted.is_file()
            && clear_key.is_file()
            && links.is_file(),
        "{} has no smoke/smoke.img, smoke/tree/, encrypted/encrypted.img, \
         encrypted/clear-key.img and links/links.img: run scripts/make-test-image.sh first",
        dir.display()
    );
    check_smoke(
        "smoke.img",
        named("smoke.img", Arc::new(FileSource::open(&smoke).unwrap())),
        &tree,
    );
    for block_size in [512, 4096] {
        let (dev, _) = usb(&smoke, block_size);
        check_smoke(&format!("usb:sim-{block_size}"), dev, &tree);
    }
    check_unplugged(&smoke);
    check_reopen(&smoke, &tree);
    check_locked(&encrypted);
    check_clear_key(&clear_key, &dir.join("encrypted/tree"));
    check_links(&links, &dir.join("links/tree"));
    // The debug build's image root (decision E11): the smoke image by its name in its directory.
    let root = api::open_image(smoke.parent().unwrap(), "smoke.img").unwrap();
    assert_eq!(root, SMOKE_ROOT);
    api::close(root).unwrap();
    println!("image: passed");
}
