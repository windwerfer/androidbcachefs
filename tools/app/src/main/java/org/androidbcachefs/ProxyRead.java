// SPDX-License-Identifier: GPL-2.0-only
package org.androidbcachefs;

import android.os.ProxyFileDescriptorCallback;
import android.system.ErrnoException;

/**
 * The reads of one open document's proxy descriptor (decision E5), each one call into the native
 * library by the handle of this open; a failure is EIO to the reading app, as is every read once
 * the volume has closed. Called on the provider's handler thread.
 */
final class ProxyRead extends ProxyFileDescriptorCallback {
    private final long handle;
    private final long size;

    ProxyRead(long handle, long size) {
        this.handle = handle;
        this.size = size;
    }

    @Override
    public long onGetSize() {
        return size;
    }

    @Override
    public int onRead(long offset, int size, byte[] data) throws ErrnoException {
        return Provider.read(handle, offset, size, data);
    }

    @Override
    public void onRelease() {
        Provider.release(handle);
    }
}
