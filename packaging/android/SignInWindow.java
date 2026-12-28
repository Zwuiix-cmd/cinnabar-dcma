package @APPLICATION_ID@;

import android.app.Activity;
import android.app.Dialog;
import android.graphics.Bitmap;
import android.graphics.Color;
import android.net.Uri;
import android.view.ViewGroup;
import android.view.Window;
import android.view.WindowManager;
import android.webkit.CookieManager;
import android.webkit.RenderProcessGoneDetail;
import android.webkit.WebResourceRequest;
import android.webkit.WebStorage;
import android.webkit.WebView;
import android.webkit.WebViewClient;
import android.widget.FrameLayout;

/** Shows Microsoft's sign-in page over the game for a native worker, in a session of its own. */
public final class SignInWindow {
    private static final Object LOCK = new Object();
    private static final int BACKGROUND = Color.rgb(0x1c, 0x18, 0x18);
    private static Activity activity;
    private static int lastClosed;
    private static SignInWindow current;

    private final int id;
    private boolean done;
    /** The redirect, empty once closed, or null when the page cannot be shown. */
    private String answer;
    /** Only the activity thread uses the views. */
    private Dialog dialog;
    private WebView view;

    private SignInWindow(int id) { this.id = id; }

    /** Publishes the activity that hosts the window; called from its onCreate. */
    static void attach(Activity host) {
        synchronized (LOCK) { activity = host; }
    }

    /** Blocks until the page redirects to `redirect`, the player closes it or `close(id)`.
     * Returns the redirect, an empty string once closed, or null when it cannot be shown. */
    public static String show(int id, String url, String redirect) throws InterruptedException {
        final Activity host;
        final SignInWindow window = new SignInWindow(id);
        synchronized (LOCK) {
            if (id <= lastClosed) return "";
            if (activity == null) return null;
            host = activity;
            current = window;
        }
        host.runOnUiThread(() -> window.open(host, url, redirect));
        synchronized (LOCK) {
            while (!window.done) LOCK.wait();
            if (current == window) current = null;
            return window.answer;
        }
    }

    /** Closes the window with this number, or keeps it from opening. */
    public static void close(int id) {
        final SignInWindow window;
        final Activity host;
        synchronized (LOCK) {
            lastClosed = Math.max(lastClosed, id);
            window = current;
            host = activity;
        }
        if (window != null && window.id <= id) host.runOnUiThread(() -> window.finish(""));
    }

    private void open(Activity host, String url, String redirect) {
        synchronized (LOCK) { if (done) return; }
        if (host.isFinishing() || host.isDestroyed()) {
            finish(null);
            return;
        }
        try {
            // The app has no other web content, so its web data is only ever a past sign-in's.
            forget();
            view = new WebView(host);
            view.setBackgroundColor(BACKGROUND);
            view.getSettings().setJavaScriptEnabled(true);
            view.getSettings().setDomStorageEnabled(true);
            view.getSettings().setAllowFileAccess(false);
            view.getSettings().setAllowContentAccess(false);
            view.setWebViewClient(new Client(redirect));
            FrameLayout frame = new FrameLayout(host);
            frame.setBackgroundColor(BACKGROUND);
            // Keeps the page clear of the system bars and the keyboard.
            frame.setFitsSystemWindows(true);
            frame.addView(view, new FrameLayout.LayoutParams(
                    ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.MATCH_PARENT));
            dialog = new Dialog(host, android.R.style.Theme_Material_NoActionBar);
            dialog.setContentView(frame);
            dialog.setOnDismissListener(dismissed -> finish(""));
            Window window = dialog.getWindow();
            window.setSoftInputMode(WindowManager.LayoutParams.SOFT_INPUT_ADJUST_RESIZE);
            window.setLayout(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.MATCH_PARENT);
            dialog.show();
            view.loadUrl(url);
        } catch (RuntimeException error) {
            // No WebView is installed, or it is being updated.
            finish(null);
        }
    }

    /** Keeps the first answer, takes the window down and wakes the worker. */
    private void finish(String result) {
        synchronized (LOCK) {
            if (done) return;
            done = true;
            answer = result;
            LOCK.notifyAll();
        }
        if (dialog != null) dialog.dismiss();
        if (view != null) {
            if (view.getParent() instanceof ViewGroup) {
                ((ViewGroup) view.getParent()).removeView(view);
            }
            view.clearCache(true);
            view.destroy();
            forget();
        }
    }

    /** Deletes cookies and site data, which WebView keeps for the whole app. */
    private static void forget() {
        CookieManager.getInstance().removeAllCookies(null);
        CookieManager.getInstance().flush();
        WebStorage.getInstance().deleteAllData();
    }

    /** Takes the app redirect instead of letting the page follow it. */
    private final class Client extends WebViewClient {
        private final String redirect;

        Client(String redirect) { this.redirect = redirect; }

        private boolean take(Uri target) {
            if (!target.toString().startsWith(redirect)) return false;
            finish(target.toString());
            return true;
        }

        @Override public boolean shouldOverrideUrlLoading(WebView page, WebResourceRequest request) {
            return take(request.getUrl());
        }

        /** Some redirects after a submitted form are only reported here. */
        @Override public void onPageStarted(WebView page, String url, Bitmap icon) {
            take(Uri.parse(url));
        }

        /** Unhandled, a crashed page would take the game down with it. */
        @Override public boolean onRenderProcessGone(WebView page, RenderProcessGoneDetail detail) {
            finish(null);
            return true;
        }
    }
}
