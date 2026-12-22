// SPDX-License-Identifier: GPL-2.0-only
package org.androidbcachefs;

import android.content.ContentResolver;
import android.database.Cursor;
import android.net.Uri;
import android.os.ParcelFileDescriptor;
import android.os.SystemClock;
import android.provider.DocumentsContract;
import android.provider.DocumentsContract.Document;
import android.provider.DocumentsContract.Root;
import android.system.ErrnoException;
import android.system.Os;
import android.system.OsConstants;
import android.util.Log;
import java.io.File;
import java.io.FileOutputStream;
import java.io.IOException;
import java.io.InputStream;
import java.io.OutputStream;
import java.nio.charset.StandardCharsets;
import java.security.MessageDigest;
import java.security.NoSuchAlgorithmException;
import java.util.ArrayList;
import java.util.List;

/**
 * Debug builds only (owner decision 2026-12-20, option A; docs/probes/provider.md): the provider
 * checked from inside the app's own uid, as adb's shell may not query it. Through the app's own
 * {@link ContentResolver}: the root listed, every document walked, every regular file read whole
 * through its proxy descriptor and hashed, each write mode tried on one file, every document
 * asked for through the root's tree URI (isChildDocument), and one document outside a
 * subdirectory's tree refused. Or, with a file named, that file held open over an unplug and a
 * replug of the stick ({@link #replug}). Writes
 * {@code selfcheck.manifest} (scripts/tree-manifest.py's format, as the provider shows the tree:
 * a symlink as its target) and {@code selfcheck.result} to the files directory, and logs one line
 * at the end. Runs on its own thread; the provider's calls run on it, its reads on the provider's
 * handler thread.
 */
final class ProviderCheck {
    static final String MANIFEST = "selfcheck.manifest";
    static final String RESULT = "selfcheck.result";

    private static final String TAG = "abfs";
    private static final String[] WRITE_MODES = {"w", "wt", "wa", "rw", "rwt"};
    /** Deeper than any test tree; a loop of directories ends here. */
    private static final int MAX_DEPTH = 64;
    /** How long {@link #replug} waits for the unplug, and again for the replug. */
    private static final long WAIT_MS = 300_000;
    private static final long POLL_MS = 500;
    /** What {@link #replug} reads of the old descriptor at a time. */
    private static final int PIECE = 4096;
    /** The smallest file whose quarters no read-ahead from its start reaches. */
    private static final long MIN_HELD = 64L << 20;

    private static final String[] ROOT_COLUMNS = {
        Root.COLUMN_ROOT_ID, Root.COLUMN_DOCUMENT_ID, Root.COLUMN_TITLE, Root.COLUMN_FLAGS
    };
    private static final String[] DOCUMENT_COLUMNS = {
        Document.COLUMN_DOCUMENT_ID, Document.COLUMN_DISPLAY_NAME, Document.COLUMN_MIME_TYPE,
        Document.COLUMN_SIZE, Document.COLUMN_FLAGS
    };

    /** A manifest line and the path it sorts by. */
    private static final class Entry {
        final byte[] path;
        final String line;

        Entry(String path, String line) {
            this.path = path.getBytes(StandardCharsets.UTF_8);
            this.line = line;
        }
    }

    private final ContentResolver resolver;
    private final File dir;
    private final String rootId;
    /** The file to hold open over a replug, in the root directory; null: the whole check. */
    private final String held;
    private final List<Entry> entries = new ArrayList<>();
    /** Every document walked: its id, its path, and "d" for a directory or "f". */
    private final List<String[]> documents = new ArrayList<>();
    private final StringBuilder report = new StringBuilder();
    private final byte[] buffer = new byte[128 * 1024];
    private String writeTried;
    private long documentFlags;

    private ProviderCheck(ContentResolver resolver, File dir, String rootId, String held) {
        this.resolver = resolver;
        this.dir = dir;
        this.rootId = rootId;
        this.held = held;
    }

    /** The root rootId checked into files in dir; the line logged at the end. Blocks. */
    static String run(ContentResolver resolver, File dir, String rootId, String held) {
        return new ProviderCheck(resolver, dir, rootId, held).run();
    }

    private String run() {
        String done;
        try {
            remove(MANIFEST);
            remove(RESULT);
        } catch (IOException e) {
            done = "selfcheck " + rootId + ": failed: removing the last result: " + e;
            Log.e(TAG, done, e);
            return done;
        }
        try {
            check();
            done = "selfcheck " + rootId + ": done: ok, " + entries.size() + " entries";
            add("status", "ok");
        } catch (Exception e) {
            done = "selfcheck " + rootId + ": failed: " + e;
            add("status", "failed\t" + e);
            Log.e(TAG, done, e);
        }
        try {
            writeManifest();
            write(RESULT, report.toString());
        } catch (IOException e) {
            done = "selfcheck " + rootId + ": failed: writing the result: " + e;
            Log.e(TAG, done, e);
            return done;
        }
        if (done.contains(": done: ")) {
            Log.i(TAG, done);
        }
        return done;
    }

    private void check() throws IOException, NoSuchAlgorithmException {
        String rootDoc = null;
        StringBuilder listed = new StringBuilder();
        Uri roots = DocumentsContract.buildRootsUri(Provider.AUTHORITY);
        try (Cursor c = query(roots, ROOT_COLUMNS)) {
            while (c.moveToNext()) {
                String id = c.getString(0);
                listed.append(' ').append(id);
                if (rootId.equals(id)) {
                    rootDoc = c.getString(1);
                    add("title", c.getString(2));
                    add("root flags", Long.toString(c.getLong(3)));
                }
            }
        }
        add("roots", listed.toString().trim());
        if (rootDoc == null) {
            throw new IOException("root " + rootId + " not listed; roots:" + listed);
        }
        add("root", rootId);
        if (held != null) {
            replug(rootDoc);
            return;
        }
        walk(rootDoc, "", 0);
        add("entries", Integer.toString(entries.size()));
        add("document flags", Long.toString(documentFlags));
        if (writeTried == null) {
            throw new IOException("no regular file to try the write modes on");
        }
        checkTree(rootDoc);
    }

    /**
     * The file {@link #held} opened and read at its start; after the unplug, and again after the
     * replug, its descriptor must fail with EIO where it was not read before; then its document id
     * opened anew and read whole, its hash in the manifest. Each step is logged: the script tells
     * the owner what to do next.
     */
    private void replug(String rootDoc) throws IOException, NoSuchAlgorithmException {
        String id = null;
        long size = 0;
        Uri children = DocumentsContract.buildChildDocumentsUri(Provider.AUTHORITY, rootDoc);
        try (Cursor c = query(children, DOCUMENT_COLUMNS)) {
            while (c.moveToNext()) {
                if (held.equals(c.getString(1))) {
                    id = c.getString(0);
                    size = c.getLong(3);
                }
            }
        }
        if (id == null || size < MIN_HELD) {
            throw new IOException(held + ": not in the root directory, or below " + MIN_HELD + " bytes");
        }
        try (ParcelFileDescriptor old =
                open(DocumentsContract.buildDocumentUri(Provider.AUTHORITY, id), "r")) {
            int n;
            try {
                n = Os.pread(old.getFileDescriptor(), buffer, 0, PIECE, 0);
            } catch (ErrnoException e) {
                throw new IOException(held + ": the read before the unplug failed", e);
            }
            if (n != PIECE) {
                throw new IOException(held + ": " + n + " bytes read before the unplug");
            }
            step("holding " + held);
            awaitListed(false);
            mustFail(old, size / 4, "after unplug");
            step("unplugged");
            awaitListed(true);
            mustFail(old, size / 2, "after replug");
            step("replugged");
            file(id, held, Long.toString(size));
        }
    }

    private void step(String what) {
        Log.i(TAG, "selfcheck " + rootId + ": step: " + what);
    }

    /** Until the provider lists the root, or no longer does; fails after {@link #WAIT_MS}. */
    private void awaitListed(boolean want) throws IOException {
        long end = SystemClock.elapsedRealtime() + WAIT_MS;
        while (listed() != want) {
            if (SystemClock.elapsedRealtime() >= end) {
                throw new IOException((want ? "the root did not come back" : "no unplug seen")
                        + " within " + WAIT_MS / 1000 + " s");
            }
            SystemClock.sleep(POLL_MS);
        }
    }

    private boolean listed() throws IOException {
        Uri roots = DocumentsContract.buildRootsUri(Provider.AUTHORITY);
        try (Cursor c = query(roots, ROOT_COLUMNS)) {
            while (c.moveToNext()) {
                if (rootId.equals(c.getString(0))) {
                    return true;
                }
            }
        }
        return false;
    }

    /** A read of old at offset, which must fail with EIO. */
    private void mustFail(ParcelFileDescriptor old, long offset, String when) throws IOException {
        int n;
        try {
            n = Os.pread(old.getFileDescriptor(), buffer, 0, PIECE, offset);
        } catch (ErrnoException e) {
            if (e.errno != OsConstants.EIO) {
                throw new IOException("the old descriptor " + when + ": not EIO", e);
            }
            add("old descriptor " + when, "EIO");
            return;
        }
        throw new IOException("the old descriptor " + when + ": read " + n + " bytes, not EIO");
    }

    /**
     * Every document asked for through the root's tree URI, which the provider allows only if
     * isChildDocument says it is below the root; then a document outside the first subdirectory,
     * through that subdirectory's tree URI, which must be refused with SecurityException.
     */
    private void checkTree(String rootDoc) throws IOException {
        Uri tree = DocumentsContract.buildTreeDocumentUri(Provider.AUTHORITY, rootDoc);
        String[] dir = null;
        for (String[] doc : documents) {
            Uri uri = DocumentsContract.buildDocumentUriUsingTree(tree, doc[0]);
            try (Cursor c = query(uri, DOCUMENT_COLUMNS)) {
                if (c.getCount() != 1) {
                    throw new IOException(doc[1] + ": " + c.getCount() + " rows through the tree");
                }
            }
            if (dir == null && "d".equals(doc[2])) {
                dir = doc;
            }
        }
        add("tree documents", Integer.toString(documents.size()));
        String[] outside = null;
        for (String[] doc : documents) {
            if (dir != null && !doc[1].equals(dir[1]) && !doc[1].startsWith(dir[1] + "/")) {
                outside = doc;
                break;
            }
        }
        if (outside == null) {
            throw new IOException("no subdirectory with a document outside it");
        }
        add("tree outside", outside[1] + " in the tree of " + dir[1]);
        Uri sub = DocumentsContract.buildTreeDocumentUri(Provider.AUTHORITY, dir[0]);
        Cursor allowed;
        try {
            allowed = query(DocumentsContract.buildDocumentUriUsingTree(sub, outside[0]),
                    DOCUMENT_COLUMNS);
        } catch (SecurityException e) {
            add("tree outside result", "refused\t" + e.getClass().getName() + ": " + e.getMessage());
            return;
        }
        allowed.close();
        add("tree outside result", "allowed");
        throw new IOException(outside[1] + ": allowed through the tree of " + dir[1]);
    }

    /** The directory documentId at path (empty: the root), its entries recorded, recursively. */
    private void walk(String documentId, String path, int depth)
            throws IOException, NoSuchAlgorithmException {
        if (depth > MAX_DEPTH) {
            throw new IOException(path + ": deeper than " + MAX_DEPTH);
        }
        Uri children = DocumentsContract.buildChildDocumentsUri(Provider.AUTHORITY, documentId);
        List<String[]> rows = new ArrayList<>();
        try (Cursor c = query(children, DOCUMENT_COLUMNS)) {
            while (c.moveToNext()) {
                documentFlags |= c.getLong(4);
                rows.add(new String[] {
                    c.getString(0), c.getString(1), c.getString(2), c.isNull(3) ? null : c.getString(3)
                });
            }
        }
        for (String[] row : rows) {
            String name = row[1];
            String child = path.isEmpty() ? name : path + "/" + name;
            boolean isDir = Document.MIME_TYPE_DIR.equals(row[2]);
            documents.add(new String[] {row[0], child, isDir ? "d" : "f"});
            if (isDir) {
                entries.add(new Entry(child, "d\t-\t-\t" + child + "\t-"));
                walk(row[0], child, depth + 1);
            } else {
                file(row[0], child, row[3]);
                if (writeTried == null) {
                    writeTried = child;
                    tryWrites(DocumentsContract.buildDocumentUri(Provider.AUTHORITY, row[0]), child);
                }
            }
        }
    }

    /** The regular file documentId at path read whole and hashed; sized its _size column. */
    private void file(String documentId, String path, String sized)
            throws IOException, NoSuchAlgorithmException {
        Uri uri = DocumentsContract.buildDocumentUri(Provider.AUTHORITY, documentId);
        MessageDigest sha = MessageDigest.getInstance("SHA-256");
        long size = 0;
        try (InputStream in = new ParcelFileDescriptor.AutoCloseInputStream(open(uri, "r"))) {
            for (int n; (n = in.read(buffer)) > 0; ) {
                sha.update(buffer, 0, n);
                size += n;
            }
        }
        if (!Long.toString(size).equals(sized)) {
            throw new IOException(path + ": read " + size + " bytes, its size column says " + sized);
        }
        StringBuilder hex = new StringBuilder();
        for (byte b : sha.digest()) {
            hex.append(Character.forDigit((b >> 4) & 0xf, 16))
                    .append(Character.forDigit(b & 0xf, 16));
        }
        entries.add(new Entry(path, "f\t" + size + "\t" + hex + "\t" + path + "\t-"));
    }

    /** Each write mode on uri: refused (the exception recorded) or, wrongly, opened. */
    private void tryWrites(Uri uri, String path) throws IOException {
        add("write modes on", path);
        String opened = null;
        for (String mode : WRITE_MODES) {
            try (ParcelFileDescriptor fd = resolver.openFileDescriptor(uri, mode)) {
                add("mode " + mode, fd == null ? "no descriptor" : "opened");
                if (fd != null) {
                    opened = mode;
                }
            } catch (UnsupportedOperationException | SecurityException | IOException e) {
                add("mode " + mode, "refused\t" + e.getClass().getName() + ": " + e.getMessage());
            }
        }
        if (opened != null) {
            throw new IOException(path + ": mode " + opened + " opened");
        }
    }

    private Cursor query(Uri uri, String[] columns) throws IOException {
        Cursor c = resolver.query(uri, columns, null, null, null);
        if (c == null) {
            throw new IOException(uri + ": no cursor");
        }
        return c;
    }

    private ParcelFileDescriptor open(Uri uri, String mode) throws IOException {
        ParcelFileDescriptor fd = resolver.openFileDescriptor(uri, mode);
        if (fd == null) {
            throw new IOException(uri + ": no descriptor");
        }
        return fd;
    }

    private void add(String key, String value) {
        report.append(key).append('\t').append(value).append('\n');
    }

    /** The entries sorted by path as bytes, as scripts/tree-manifest.py sorts them. */
    private void writeManifest() throws IOException {
        entries.sort((a, b) -> compare(a.path, b.path));
        StringBuilder text = new StringBuilder();
        for (Entry e : entries) {
            text.append(e.line).append('\n');
        }
        write(MANIFEST, text.toString());
    }

    private static int compare(byte[] a, byte[] b) {
        for (int i = 0; i < Math.min(a.length, b.length); i++) {
            int d = (a[i] & 0xff) - (b[i] & 0xff);
            if (d != 0) {
                return d;
            }
        }
        return a.length - b.length;
    }

    /** name in dir removed, if it is there. */
    private void remove(String name) throws IOException {
        File file = new File(dir, name);
        if (file.exists() && !file.delete()) {
            throw new IOException(file + ": delete failed");
        }
    }

    /** text written whole to name in dir: a temporary file, then renamed. */
    private void write(String name, String text) throws IOException {
        File tmp = new File(dir, name + ".tmp");
        try (OutputStream out = new FileOutputStream(tmp)) {
            out.write(text.getBytes(StandardCharsets.UTF_8));
        }
        if (!tmp.renameTo(new File(dir, name))) {
            throw new IOException(tmp + ": rename failed");
        }
    }
}
