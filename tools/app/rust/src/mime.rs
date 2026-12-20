// SPDX-License-Identifier: GPL-2.0-only
//! A document's MIME type from its name's extension (decision E7): a small table, matched without
//! regard to case; `application/octet-stream` otherwise (documents-provider.md, *Documents*).

/// The type of a document that is not in [`TABLE`].
pub const UNKNOWN: &str = "application/octet-stream";

/// A directory's type: `DocumentsContract.Document.MIME_TYPE_DIR`.
pub const DIR: &str = "vnd.android.document/directory";

/// Extensions, lower-case, and their types.
const TABLE: &[(&str, &str)] = &[
    ("7z", "application/x-7z-compressed"),
    ("aac", "audio/aac"),
    ("apk", "application/vnd.android.package-archive"),
    ("avi", "video/x-msvideo"),
    ("bmp", "image/bmp"),
    ("css", "text/css"),
    ("csv", "text/csv"),
    ("doc", "application/msword"),
    (
        "docx",
        "application/vnd.openxmlformats-officedocument.wordprocessingml.document",
    ),
    ("epub", "application/epub+zip"),
    ("flac", "audio/flac"),
    ("gif", "image/gif"),
    ("gz", "application/gzip"),
    ("heic", "image/heic"),
    ("htm", "text/html"),
    ("html", "text/html"),
    ("jpeg", "image/jpeg"),
    ("jpg", "image/jpeg"),
    ("js", "text/javascript"),
    ("json", "application/json"),
    ("m4a", "audio/mp4"),
    ("md", "text/markdown"),
    ("mkv", "video/x-matroska"),
    ("mov", "video/quicktime"),
    ("mp3", "audio/mpeg"),
    ("mp4", "video/mp4"),
    ("odp", "application/vnd.oasis.opendocument.presentation"),
    ("ods", "application/vnd.oasis.opendocument.spreadsheet"),
    ("odt", "application/vnd.oasis.opendocument.text"),
    ("ogg", "audio/ogg"),
    ("opus", "audio/ogg"),
    ("pdf", "application/pdf"),
    ("png", "image/png"),
    (
        "pptx",
        "application/vnd.openxmlformats-officedocument.presentationml.presentation",
    ),
    ("svg", "image/svg+xml"),
    ("tar", "application/x-tar"),
    ("tif", "image/tiff"),
    ("tiff", "image/tiff"),
    ("txt", "text/plain"),
    ("wav", "audio/x-wav"),
    ("webm", "video/webm"),
    ("webp", "image/webp"),
    (
        "xlsx",
        "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
    ),
    ("xml", "text/xml"),
    ("zip", "application/zip"),
];

/// The type of a file named @name: by what follows its last dot, if the name is more than that.
pub fn of_name(name: &str) -> &'static str {
    let Some((stem, ext)) = name.rsplit_once('.') else {
        return UNKNOWN;
    };
    if stem.is_empty() || ext.is_empty() {
        return UNKNOWN;
    }
    let ext = ext.to_ascii_lowercase();
    TABLE
        .binary_search_by(|(e, _)| (*e).cmp(ext.as_str()))
        .map_or(UNKNOWN, |i| TABLE[i].1)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_table_is_sorted_lower_case_and_unique() {
        assert!(TABLE.windows(2).all(|w| w[0].0 < w[1].0));
        assert!(TABLE.iter().all(|(e, _)| *e == e.to_ascii_lowercase()));
    }

    #[test]
    fn types_come_from_the_last_extension() {
        for (name, mime) in [
            ("hello.txt", "text/plain"),
            ("Photo.JPG", "image/jpeg"),
            ("archive.tar.gz", "application/gzip"),
            ("a.b.zip", "application/zip"),
            ("noext", UNKNOWN),
            (".hidden", UNKNOWN),
            ("trailing.", UNKNOWN),
            ("big.bin", UNKNOWN),
            ("weird.t\u{e9}xt", UNKNOWN),
        ] {
            assert_eq!(of_name(name), mime, "{name}");
        }
    }
}
