// SPDX-License-Identifier: GPL-2.0-only
package org.androidbcachefs;

import android.annotation.SuppressLint;
import android.content.res.Configuration;
import android.opengl.GLSurfaceView;
import android.util.Log;
import android.view.MotionEvent;
import android.view.WindowInsets;
import javax.microedition.khronos.egl.EGLConfig;
import javax.microedition.khronos.opengles.GL10;

/**
 * The surface of the app's screens, which the native library draws with OpenGL ES (plan-goal6 S5).
 * This view only passes on what Android tells it. Every native call runs on its render thread, in
 * order; none waits for the disk. The main thread waits for none of them, but GLSurfaceView lets it
 * wait for the frame in hand when the surface changes or the app stops.
 */
@SuppressLint("ViewConstructor") // made by MainActivity only, never from a layout
final class UiView extends GLSurfaceView implements GLSurfaceView.Renderer {
    /** There is a new OpenGL context; whatever lived in an earlier one is gone. */
    private static native void created();

    /** The app was started, or came back to the screen. */
    private static native void resumed();

    /** The screen's density, the user's size of text, dark or not, and what the bars cover. */
    private static native void window(float density, float fontScale, boolean night,
            int left, int top, int right, int bottom);

    /** One touch, as MotionEvent has it, its place in pixels. */
    private static native void touch(int action, int pointer, float x, float y);

    /** The system's Back; false if it leaves the app. */
    private static native boolean goBack();

    /** One frame; the answer is for {@link #after}. */
    private static native long draw(int width, int height);

    /** Whether a frame is due, answered as by {@link #draw}. */
    private static native long due();

    /** What the user pressed that Java has to do, for {@link MainActivity#act}, or null. */
    private static native String[] action();

    private static final long SECOND_FRAME_MS = 500;

    private final MainActivity owner;
    private final Runnable ask = this::ask;
    /** Used on the main thread only. */
    private WindowInsets insets = new WindowInsets.Builder().build();
    private boolean started;
    /** The surface's size, used on the render thread only. */
    private int width;
    private int height;

    UiView(MainActivity owner) {
        super(owner);
        this.owner = owner;
        // No press through the window of another app that lies over this one.
        setFilterTouchesWhenObscured(true);
        setEGLContextClientVersion(2);
        setPreserveEGLContextOnPause(true);
        setRenderer(this);
        setRenderMode(RENDERMODE_WHEN_DIRTY);
        queueEvent(() -> {
            // GLSurfaceView throws on this thread if there is no OpenGL: the app must outlive that.
            Thread.currentThread().setUncaughtExceptionHandler((thread, e) -> {
                Log.e("abfs", "the screen cannot be drawn, plain text from now on", e);
                owner.runOnUiThread(owner::showText);
            });
            UsbVolumes.load();
        });
        tellWindow();
    }

    @SuppressWarnings("deprecation") // the insets by type are API 30; minSdk is 29
    private void tellWindow() {
        Configuration now = getResources().getConfiguration();
        float density = getResources().getDisplayMetrics().density;
        float fontScale = now.fontScale;
        boolean night = (now.uiMode & Configuration.UI_MODE_NIGHT_MASK)
                == Configuration.UI_MODE_NIGHT_YES;
        int left = insets.getSystemWindowInsetLeft();
        int top = insets.getSystemWindowInsetTop();
        int right = insets.getSystemWindowInsetRight();
        int bottom = insets.getSystemWindowInsetBottom();
        queueEvent(() -> window(density, fontScale, night, left, top, right, bottom));
        requestRender();
    }

    @Override
    public WindowInsets onApplyWindowInsets(WindowInsets now) {
        insets = now;
        tellWindow();
        return super.onApplyWindowInsets(now);
    }

    @Override
    protected void onConfigurationChanged(Configuration now) {
        super.onConfigurationChanged(now);
        tellWindow();
    }

    @Override
    public boolean onTouchEvent(MotionEvent event) {
        int action = event.getActionMasked();
        // A move is of every finger that is down, anything else of one.
        boolean move = action == MotionEvent.ACTION_MOVE;
        int first = move ? 0 : event.getActionIndex();
        int last = move ? event.getPointerCount() - 1 : first;
        for (int i = first; i <= last; i++) {
            int pointer = event.getPointerId(i);
            float x = event.getX(i);
            float y = event.getY(i);
            queueEvent(() -> touch(action, pointer, x, y));
        }
        requestRender();
        if (action == MotionEvent.ACTION_UP) {
            performClick();
        }
        return true;
    }

    /** For accessibility services only: what was pressed is found by {@link #touch}. */
    @Override
    public boolean performClick() {
        return super.performClick();
    }

    /** The system's Back, on the main thread. */
    void back() {
        queueEvent(() -> {
            if (goBack()) {
                requestRender();
            } else {
                owner.runOnUiThread(owner::leave);
            }
        });
    }

    @Override
    public void onResume() {
        // Before the render thread goes on, so that no frame comes first.
        queueEvent(UiView::resumed);
        super.onResume();
        started = true;
        // GLSurfaceView may find only after the first frame that the OpenGL context was lost, and
        // makes a new one when it is asked for another.
        postDelayed(this::requestRender, SECOND_FRAME_MS);
    }

    @Override
    public void onPause() {
        started = false;
        super.onPause();
    }

    @Override
    public void onSurfaceCreated(GL10 gl, EGLConfig config) {
        created();
    }

    @Override
    public void onSurfaceChanged(GL10 gl, int width, int height) {
        this.width = width;
        this.height = height;
    }

    @Override
    public void onDrawFrame(GL10 gl) {
        after(draw(width, height));
        String[] action = action();
        if (action != null) {
            owner.runOnUiThread(() -> owner.act(action));
        }
    }

    /** What the library answered: draw at once, ask again in so many milliseconds, or give up. */
    private void after(long next) {
        if (next < 0) {
            owner.runOnUiThread(owner::showText);
        } else if (next == 0) {
            requestRender();
        } else {
            removeCallbacks(ask);
            postDelayed(ask, next);
        }
    }

    /** On the main thread; a stopped app does not ask, and draws once it starts. */
    private void ask() {
        if (started) {
            queueEvent(() -> after(due()));
        }
    }
}
