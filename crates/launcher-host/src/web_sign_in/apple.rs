//! The system's sign-in session on macOS and iOS. It shows the page in a private browser window
//! over the game, takes the redirect itself and keeps the page's content out of this process.

use std::{
    cell::RefCell,
    sync::{
        Arc, Mutex, PoisonError,
        atomic::{AtomicU64, Ordering},
    },
};

use block2::{DynBlock, RcBlock};
use dispatch2::DispatchQueue;
use objc2::{
    DefinedClass, MainThreadMarker, MainThreadOnly, class, define_class, msg_send,
    rc::{Allocated, Retained},
    runtime::{AnyObject, Bool},
};
use objc2_foundation::{NSError, NSObject, NSString, NSURL};

#[cfg(target_os = "macos")]
use objc2_app_kit::{NSApplication, NSWindow as Window};
#[cfg(target_os = "ios")]
use objc2_ui_kit::{UIApplication, UIWindow as Window};

use super::{Answer, Page};

/// `ASWebAuthenticationSessionErrorCodeCanceledLogin`: the player closed the page.
const CANCELED_LOGIN: isize = 1;

#[link(name = "AuthenticationServices", kind = "framework")]
unsafe extern "C" {}

thread_local! {
    /// The session on screen, by its handle's number. Only the main thread's copy is used.
    static CURRENT: RefCell<Option<(u64, Session)>> = const { RefCell::new(None) };
}

/// A started session and its anchor, which the session itself holds only weakly.
struct Session {
    session: Retained<AnyObject>,
    _anchor: Retained<Anchor>,
}

define_class!(
    // SAFETY: NSObject has no subclassing requirements and the class does not implement Drop.
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "CinnabarSignInAnchor"]
    #[ivars = Retained<Window>]
    struct Anchor;

    impl Anchor {
        /// The one method of `ASWebAuthenticationPresentationContextProviding`.
        #[unsafe(method_id(presentationAnchorForWebAuthenticationSession:))]
        fn window(&self, _session: &AnyObject) -> Retained<Window> {
            self.ivars().clone()
        }
    }
);

/// Cancels the session, or keeps it from opening, when dropped.
#[derive(Debug)]
pub(super) struct Handle(u64);

impl Drop for Handle {
    fn drop(&mut self) {
        let id = self.0;
        // The main queue is serial, so this always follows the block that opens the session.
        DispatchQueue::main().exec_async(move || {
            let ended = CURRENT.with_borrow_mut(|current| current.take_if(|(open, _)| *open == id));
            if let Some((_, ended)) = ended {
                // SAFETY: `cancel` takes no arguments and is ignored by a finished session.
                let () = unsafe { msg_send![&*ended.session, cancel] };
            }
        });
    }
}

pub(super) fn available() -> bool {
    true
}

/// Opens the page from the main thread; `done` gets `None` when the player closed it.
pub(super) fn open(page: Page, done: impl FnOnce(Option<Answer>) + Send + 'static) -> Handle {
    static NEXT_ID: AtomicU64 = AtomicU64::new(0);
    let id = NEXT_ID.fetch_add(1, Ordering::Relaxed);
    let done = Mutex::new(Some(done));
    // A session that fails to start may report it twice, and only the first answer counts.
    let done = Arc::new(move |answer| {
        let done = done.lock().unwrap_or_else(PoisonError::into_inner).take();
        if let Some(done) = done {
            done(answer);
        }
    });
    DispatchQueue::main().exec_async(move || {
        let finish = Arc::clone(&done);
        match start(&page, move |answer| finish(answer)) {
            Some(session) => CURRENT.set(Some((id, session))),
            None => {
                tracing::warn!("the sign-in session did not start; using a code");
                done(Some(Answer::UseCode));
            }
        }
    });
    Handle(id)
}

/// Starts a session over the game's window; must run on the main thread.
fn start(page: &Page, done: impl Fn(Option<Answer>) + 'static) -> Option<Session> {
    let mtm = MainThreadMarker::new()?;
    let window = game_window(mtm)?;
    let url = NSURL::URLWithString(&NSString::from_str(&page.authorize_url))?;
    let (scheme, _) = page.redirect_uri.split_once(':')?;
    let completion = RcBlock::new(move |redirect: *mut NSURL, error: *mut NSError| {
        // SAFETY: the system passes null or an object that lives for the call.
        let (redirect, error) = unsafe { (redirect.as_ref(), error.as_ref()) };
        done(answer(
            redirect
                .and_then(NSURL::absoluteString)
                .map(|url| url.to_string()),
            error.map(|error| error.code()),
        ));
    });
    let completion: &DynBlock<dyn Fn(*mut NSURL, *mut NSError)> = &completion;
    let anchor = Anchor::alloc(mtm).set_ivars(window);
    // SAFETY: NSObject's `init` takes no arguments.
    let anchor: Retained<Anchor> = unsafe { msg_send![super(anchor), init] };
    // SAFETY: the selectors, arguments and results are those ASWebAuthenticationSession declares;
    // it copies the completion block, and `Session` keeps the weakly held anchor alive.
    let (session, started) = unsafe {
        let session: Allocated<AnyObject> = msg_send![class!(ASWebAuthenticationSession), alloc];
        let session: Retained<AnyObject> = msg_send![
            session,
            initWithURL: &*url,
            callbackURLScheme: &*NSString::from_str(scheme),
            completionHandler: completion
        ];
        let () = msg_send![&*session, setPresentationContextProvider: &*anchor];
        let () = msg_send![&*session, setPrefersEphemeralWebBrowserSession: Bool::YES];
        let started: bool = msg_send![&*session, start];
        (session, started)
    };
    started.then_some(Session {
        session,
        _anchor: anchor,
    })
}

/// The completion's meaning: the redirect, a page the player closed, or one that never showed.
fn answer(redirect: Option<String>, error: Option<isize>) -> Option<Answer> {
    match (redirect, error) {
        (Some(redirect), _) => Some(Answer::Redirect(redirect)),
        (None, Some(CANCELED_LOGIN)) => None,
        (None, code) => {
            tracing::warn!(?code, "sign-in session failed; using a code");
            Some(Answer::UseCode)
        }
    }
}

#[cfg(target_os = "macos")]
fn game_window(mtm: MainThreadMarker) -> Option<Retained<Window>> {
    let app = NSApplication::sharedApplication(mtm);
    app.keyWindow()
        .or_else(|| app.mainWindow())
        .or_else(|| app.windows().firstObject())
}

#[cfg(target_os = "ios")]
fn game_window(mtm: MainThreadMarker) -> Option<Retained<Window>> {
    // The app has a single scene, which is all the replacement API adds.
    #[allow(deprecated)]
    UIApplication::sharedApplication(mtm).keyWindow()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_closed_page_ends_the_attempt_without_an_answer() {
        let redirect = || Some("ms-xal-1://auth?code=a".to_owned());
        assert!(matches!(
            answer(redirect(), None),
            Some(Answer::Redirect(_))
        ));
        assert!(answer(None, Some(CANCELED_LOGIN)).is_none());
        assert!(matches!(answer(None, Some(3)), Some(Answer::UseCode)));
        assert!(matches!(answer(None, None), Some(Answer::UseCode)));
    }
}
