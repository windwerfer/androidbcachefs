// SPDX-License-Identifier: GPL-2.0-only
package org.androidbcachefs;

import android.content.Context;
import android.database.Cursor;
import android.os.CancellationSignal;
import android.os.Handler;
import android.os.HandlerThread;
import android.os.ParcelFileDescriptor;
import android.os.storage.StorageManager;
import android.provider.DocumentsContract;
import android.provider.DocumentsProvider;
import android.system.ErrnoException;
import java.io.FileNotFoundException;
import java.io.IOException;

/**
 * The open bcachefs filesystems, read-only, to other apps through the system's file picker
 * (documents-provider.md). Every query and read is one call into the native library, which builds
 * the rows in the projection asked for and throws what Android expects. A document opens as a proxy
 * descriptor (decision E5) whose reads come to {@link ProxyRead} on one handler thread. Called on
 * binder threads, never the main thread, except {@link #onCreate}, which calls nothing native.
 */
public final class Provider extends DocumentsProvider {
    /** The provider's authority, as in the manifest. */
    static final String AUTHORITY = "org.androidbcachefs.documents";

    /** A row per open filesystem. */
    private static native Cursor roots(String[] projection) throws FileNotFoundException;

    /** The document id's row. */
    private static native Cursor document(String id, String[] projection)
            throws FileNotFoundException;

    /** The rows of the directory id's entries that are shown; a warning in the extras. */
    private static native Cursor children(String id, String[] projection)
            throws FileNotFoundException;

    /**
     * The regular file id opened: {handle, size}, the handle valid while this open of its volume
     * lasts; any mode but "r" throws UnsupportedOperationException.
     */
    private static native long[] open(String id, String mode) throws FileNotFoundException;

    /** Up to size bytes from offset of the document open as handle into data; the number read. */
    static native int read(long handle, long offset, int size, byte[] data) throws ErrnoException;

    /** The handle of open freed; never throws. */
    static native void release(long handle);

    /** Whether id is parentId or below it; false for anything else, never throws. */
    private static native boolean isChild(String parentId, String id);

    private Handler proxyReads;

    @Override
    public boolean onCreate() {
        HandlerThread thread = new HandlerThread("abfs-proxy");
        thread.start();
        proxyReads = new Handler(thread.getLooper());
        UsbVolumes.init(context());
        return true;
    }

    @Override
    public Cursor queryRoots(String[] projection) throws FileNotFoundException {
        UsbVolumes.load();
        Cursor rows = roots(projection);
        rows.setNotificationUri(
                context().getContentResolver(), DocumentsContract.buildRootsUri(AUTHORITY));
        return rows;
    }

    @Override
    public Cursor queryDocument(String documentId, String[] projection)
            throws FileNotFoundException {
        UsbVolumes.load();
        return document(documentId, projection);
    }

    @Override
    public Cursor queryChildDocuments(String parentDocumentId, String[] projection, String sortOrder)
            throws FileNotFoundException {
        UsbVolumes.load();
        Cursor rows = children(parentDocumentId, projection);
        rows.setNotificationUri(
                context().getContentResolver(),
                DocumentsContract.buildChildDocumentsUri(AUTHORITY, parentDocumentId));
        return rows;
    }

    @Override
    public ParcelFileDescriptor openDocument(
            String documentId, String mode, CancellationSignal signal)
            throws FileNotFoundException {
        UsbVolumes.load();
        StorageManager storage = context().getSystemService(StorageManager.class);
        if (storage == null) {
            throw new FileNotFoundException("no StorageManager");
        }
        long[] opened = open(documentId, mode);
        try {
            return storage.openProxyFileDescriptor(
                    ParcelFileDescriptor.MODE_READ_ONLY,
                    new ProxyRead(opened[0], opened[1]),
                    proxyReads);
        } catch (IOException e) {
            release(opened[0]);
            FileNotFoundException thrown = new FileNotFoundException(e.getMessage());
            thrown.initCause(e);
            throw thrown;
        }
    }

    /** For tree URIs (ACTION_OPEN_DOCUMENT_TREE): the roots carry FLAG_SUPPORTS_IS_CHILD. */
    @Override
    public boolean isChildDocument(String parentDocumentId, String documentId) {
        UsbVolumes.load();
        return isChild(parentDocumentId, documentId);
    }

    // Read-only (documents-provider.md): every call that would change the disk throws, whatever
    // the base class does.

    @Override
    public String createDocument(String parentDocumentId, String mimeType, String displayName) {
        throw new UnsupportedOperationException("read-only: create");
    }

    @Override
    public void deleteDocument(String documentId) {
        throw new UnsupportedOperationException("read-only: delete");
    }

    @Override
    public String renameDocument(String documentId, String displayName) {
        throw new UnsupportedOperationException("read-only: rename");
    }

    @Override
    public String moveDocument(
            String sourceDocumentId, String sourceParentDocumentId, String targetParentDocumentId) {
        throw new UnsupportedOperationException("read-only: move");
    }

    @Override
    public String copyDocument(String sourceDocumentId, String targetParentDocumentId) {
        throw new UnsupportedOperationException("read-only: copy");
    }

    @Override
    public void removeDocument(String documentId, String parentDocumentId) {
        throw new UnsupportedOperationException("read-only: remove");
    }

    /** The provider's context: set before onCreate, never null after. */
    private Context context() {
        Context context = getContext();
        if (context == null) {
            throw new IllegalStateException("the provider has no context");
        }
        return context;
    }
}
