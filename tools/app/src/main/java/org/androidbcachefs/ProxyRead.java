// SPDX-License-Identifier: GPL-2.0-only
package org.androidbcachefs;

import android.os.ProxyFileDescriptorCallback;
import android.system.ErrnoException;

/**
 * The reads of one open document's proxy descriptor (decision E5), each one call into the native
 * library; a failure is EIO to the reading app. Called on the provider's handler thread.
 */
final class ProxyRead extends ProxyFileDescriptorCallback {
    private final String id;
    private final long size;

    ProxyRead(String id, long size) {
        this.id = id;
        this.size = size;
    }

    @Override
    public long onGetSize() {
        return size;
    }

    @Override
    public int onRead(long offset, int size, byte[] data) throws ErrnoException {
        return Provider.read(id, offset, size, data);
    }

    @Override
    public void onRelease() {}
}
