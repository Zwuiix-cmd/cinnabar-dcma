//! The WebKitGTK sign-in window. It runs in a process of its own, the client's executable with
//! [`WINDOW_FLAG`], because GTK cannot share the game's process and WebKitGTK is optional: it is
//! only loaded there, and a system without it gets a device code.
//!
//! The parent writes the page as one JSON line and keeps stdin open; its end closes the window.
//! The window prints the redirect, and exits with 0 unless it could not show the page.

use std::{
    ffi::{CStr, CString, c_char, c_int, c_uchar, c_uint, c_void},
    io::{Read, Write},
    process::{ChildStdin, Command, Stdio},
    ptr::{null, null_mut},
    sync::{Arc, Mutex, PoisonError},
    thread,
};

use anyhow::{Context, Result, bail};
use libloading::Library;

use super::{Answer, Page};
use crate::lifecycle::children;

/// Runs the executable as the sign-in window; see [`run_window`].
pub const WINDOW_FLAG: &str = "--web-sign-in-window";
const LIBRARY: &str = "libwebkit2gtk-4.1.so.0";
const SIZE: (c_int, c_int) = (500, 680);

/// The window's stdin, whose end closes it; `None` once it has.
#[derive(Debug)]
pub(super) struct Handle(Arc<Mutex<Option<ChildStdin>>>);

impl Drop for Handle {
    fn drop(&mut self) {
        self.0.lock().unwrap_or_else(PoisonError::into_inner).take();
    }
}

/// Whether to try the window; one that cannot load WebKitGTK answers with a code at once.
pub(super) fn available() -> bool {
    true
}

/// Opens the window; `done` gets `None` when it was closed without an answer.
pub(super) fn open(page: Page, done: impl FnOnce(Option<Answer>) + Send + 'static) -> Handle {
    let started = std::env::current_exe()
        .context("locate the client")
        .and_then(|client| {
            let mut command = Command::new(client);
            command.arg(WINDOW_FLAG);
            start(command, &page)
        });
    let (stdin, child) = match started {
        Ok(started) => started,
        Err(error) => {
            tracing::warn!("sign-in window did not start; using a code: {error:#}");
            done(Some(Answer::UseCode));
            return Handle(Arc::default());
        }
    };
    let handle = Handle(Arc::new(Mutex::new(Some(stdin))));
    thread::spawn(move || {
        let mut output = String::new();
        if let Some(mut stdout) = child.take_stdout() {
            let _ = stdout.read_to_string(&mut output);
        }
        let shown = child.wait().is_some_and(|status| status.success());
        done(answer(&output, &page.redirect_uri, shown));
    });
    handle
}

/// Starts the window's process and sends it the page.
fn start(mut command: Command, page: &Page) -> Result<(ChildStdin, children::Spawned)> {
    command
        // The DMA-BUF renderer shows a blank page on several GPU drivers.
        .env("WEBKIT_DISABLE_DMABUF_RENDERER", "1")
        .env("GTK_THEME", "Adwaita:dark")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    let child = children::spawn(&mut command)?;
    let mut stdin = child.take_stdin().context("the window has no stdin")?;
    let line = serde_json::to_string(&(&page.authorize_url, &page.redirect_uri))?;
    writeln!(stdin, "{line}")?;
    Ok((stdin, child))
}

/// Reads the window's output, in which libraries may have printed lines of their own.
fn answer(output: &str, redirect: &str, shown: bool) -> Option<Answer> {
    match output.lines().find(|line| line.starts_with(redirect)) {
        Some(line) => Some(Answer::Redirect(line.to_owned())),
        None => (!shown).then_some(Answer::UseCode),
    }
}

/// Shows the page read from stdin and returns the process's exit code.
pub fn run_window() -> i32 {
    // The parent uses a code instead, and this process has no log of its own.
    i32::from(show().is_err())
}

type Object = *mut c_void;

/// Declares the C functions the window uses and loads them from one library and its dependencies.
macro_rules! functions {
    ($($name:ident($($argument:ty),*) $(-> $result:ty)?;)*) => {
        struct Gtk {
            $($name: unsafe extern "C" fn($($argument),*) $(-> $result)?,)*
        }

        impl Gtk {
            /// # Safety
            /// `library` must be WebKitGTK 4.1 and stay loaded for as long as the result is used.
            unsafe fn load(library: &Library) -> Result<Self, libloading::Error> {
                // SAFETY: each signature is the one its library's headers declare.
                unsafe {
                    Ok(Self { $($name: *library.get(stringify!($name).as_bytes())?,)* })
                }
            }
        }
    };
}

functions! {
    g_set_prgname(*const c_char);
    g_signal_connect_data(Object, *const c_char, *const c_void, Object, *const c_void, c_uint) -> u64;
    gdk_pixbuf_loader_new() -> Object;
    gdk_pixbuf_loader_write(Object, *const c_uchar, usize, *mut Object) -> c_int;
    gdk_pixbuf_loader_close(Object, *mut Object) -> c_int;
    gdk_pixbuf_loader_get_pixbuf(Object) -> Object;
    gdk_rgba_parse(*mut Rgba, *const c_char) -> c_int;
    gtk_init_check(*mut c_int, *mut *mut *mut c_char) -> c_int;
    gtk_main();
    gtk_main_quit();
    gtk_window_new(c_int) -> Object;
    gtk_window_set_title(Object, *const c_char);
    gtk_window_set_default_size(Object, c_int, c_int);
    gtk_window_set_position(Object, c_int);
    gtk_window_set_icon(Object, Object);
    gtk_window_present(Object);
    gtk_container_add(Object, Object);
    gtk_widget_show_all(Object);
    webkit_web_context_new_ephemeral() -> Object;
    webkit_web_view_new_with_context(Object) -> Object;
    webkit_web_view_set_background_color(Object, *const Rgba);
    webkit_web_view_load_uri(Object, *const c_char);
    webkit_navigation_policy_decision_get_navigation_action(Object) -> Object;
    webkit_navigation_action_get_request(Object) -> Object;
    webkit_uri_request_get_uri(Object) -> *const c_char;
    webkit_policy_decision_ignore(Object);
}

/// `GdkRGBA` of GTK 3.
#[repr(C)]
#[derive(Default)]
struct Rgba([f64; 4]);

/// `GTK_WIN_POS_CENTER`.
const POSITION_CENTER: c_int = 1;
/// `WEBKIT_POLICY_DECISION_TYPE_NAVIGATION_ACTION`.
const NAVIGATION_ACTION: c_int = 0;

/// What the signal handlers reach through their user data.
struct Window {
    gtk: Gtk,
    redirect: String,
    crashed: std::cell::Cell<bool>,
}

fn show() -> Result<()> {
    let mut line = String::new();
    std::io::stdin().read_line(&mut line)?;
    let (authorize, redirect): (String, String) = serde_json::from_str(&line)?;
    // The end of stdin means the attempt or the game itself is over.
    thread::spawn(|| {
        let _ = std::io::copy(&mut std::io::stdin().lock(), &mut std::io::sink());
        std::process::exit(0);
    });
    let authorize = CString::new(authorize)?;
    let title = CString::new(super::title())?;
    // SAFETY: loading runs the libraries' own initializers, before this process uses GTK.
    let library = unsafe { Library::new(LIBRARY)? };
    let window = Window {
        // SAFETY: the library is WebKitGTK 4.1 and outlives the window.
        gtk: unsafe { Gtk::load(&library)? },
        redirect,
        crashed: std::cell::Cell::new(false),
    };
    let gtk = &window.gtk;
    let data = std::ptr::from_ref(&window).cast_mut().cast::<c_void>();
    // SAFETY: every call is made on this one thread with live objects and the types the headers
    // declare; `window` outlives the main loop, after which the process ends.
    unsafe {
        // Wayland shows the icon of the desktop entry with this name.
        (gtk.g_set_prgname)(c"cinnabar".as_ptr());
        if (gtk.gtk_init_check)(null_mut(), null_mut()) == 0 {
            bail!("no display");
        }
        let top = (gtk.gtk_window_new)(0);
        (gtk.gtk_window_set_title)(top, title.as_ptr());
        (gtk.gtk_window_set_default_size)(top, SIZE.0, SIZE.1);
        (gtk.gtk_window_set_position)(top, POSITION_CENTER);
        let icon = (gtk.gdk_pixbuf_loader_new)();
        let png = launcher::branding::ICON;
        (gtk.gdk_pixbuf_loader_write)(icon, png.as_ptr(), png.len(), null_mut());
        (gtk.gdk_pixbuf_loader_close)(icon, null_mut());
        (gtk.gtk_window_set_icon)(top, (gtk.gdk_pixbuf_loader_get_pixbuf)(icon));
        let view = (gtk.webkit_web_view_new_with_context)((gtk.webkit_web_context_new_ephemeral)());
        let mut background = Rgba::default();
        (gtk.gdk_rgba_parse)(&raw mut background, c"#1c1818".as_ptr());
        (gtk.webkit_web_view_set_background_color)(view, &raw const background);
        for (object, signal, handler) in [
            (view, c"decide-policy", decide_policy as *const c_void),
            (view, c"web-process-terminated", terminated as *const c_void),
            (top, c"destroy", destroyed as *const c_void),
        ] {
            (gtk.g_signal_connect_data)(object, signal.as_ptr(), handler, data, null(), 0);
        }
        (gtk.gtk_container_add)(top, view);
        (gtk.webkit_web_view_load_uri)(view, authorize.as_ptr());
        (gtk.gtk_widget_show_all)(top);
        (gtk.gtk_window_present)(top);
        (gtk.gtk_main)();
    }
    if window.crashed.get() {
        bail!("the browser process ended");
    }
    // Unloading GTK is not supported.
    std::mem::forget(library);
    Ok(())
}

/// Takes the app redirect instead of letting the page follow it.
unsafe extern "C" fn decide_policy(
    _view: Object,
    decision: Object,
    kind: c_int,
    data: Object,
) -> c_int {
    // SAFETY: `show` passed its `Window`, which outlives the main loop.
    let window = unsafe { &*data.cast::<Window>() };
    if kind != NAVIGATION_ACTION {
        return 0;
    }
    let gtk = &window.gtk;
    // SAFETY: a navigation decision always has an action, a request and an address.
    let target = unsafe {
        let action = (gtk.webkit_navigation_policy_decision_get_navigation_action)(decision);
        let request = (gtk.webkit_navigation_action_get_request)(action);
        CStr::from_ptr((gtk.webkit_uri_request_get_uri)(request)).to_string_lossy()
    };
    if !target.starts_with(&window.redirect) {
        return 0;
    }
    // A failed write means the client is gone, and stdin's end closes the window.
    let _ = writeln!(std::io::stdout(), "{target}");
    // SAFETY: the decision is live, and the main loop runs this handler.
    unsafe {
        (gtk.webkit_policy_decision_ignore)(decision);
        (gtk.gtk_main_quit)();
    }
    1
}

unsafe extern "C" fn terminated(_view: Object, _reason: c_int, data: Object) {
    // SAFETY: as in `decide_policy`.
    let window = unsafe { &*data.cast::<Window>() };
    window.crashed.set(true);
    // SAFETY: the main loop runs this handler.
    unsafe { (window.gtk.gtk_main_quit)() };
}

unsafe extern "C" fn destroyed(_top: Object, data: Object) {
    // SAFETY: as in `decide_policy`; the main loop runs this handler.
    unsafe { ((*data.cast::<Window>()).gtk.gtk_main_quit)() };
}

#[cfg(test)]
mod tests {
    use super::*;

    const REDIRECT: &str = "ms-xal-1://auth";

    #[test]
    fn the_redirect_is_found_among_library_output() {
        let output = format!("Gtk-Message: hello\n{REDIRECT}?code=a\n");
        let Some(Answer::Redirect(redirect)) = answer(&output, REDIRECT, true) else {
            panic!("expected the redirect")
        };
        assert_eq!(redirect, format!("{REDIRECT}?code=a"));
        assert!(answer("", REDIRECT, true).is_none());
        assert!(matches!(answer("", REDIRECT, false), Some(Answer::UseCode)));
    }

    #[test]
    fn the_window_gets_the_page_and_ends_with_its_stdin() {
        let page = Page {
            authorize_url: "https://login.live.com/?a=\"b\"".into(),
            redirect_uri: REDIRECT.into(),
        };
        let (stdin, child) = start(Command::new("cat"), &page).unwrap();
        drop(stdin);
        let mut line = String::new();
        child
            .take_stdout()
            .unwrap()
            .read_to_string(&mut line)
            .unwrap();
        let sent: (String, String) = serde_json::from_str(&line).unwrap();
        assert_eq!(sent, (page.authorize_url, page.redirect_uri));
        assert!(child.wait().unwrap().success());
    }
}
