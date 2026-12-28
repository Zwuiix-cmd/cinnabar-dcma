//! The sign-in page in a WebView over the game, shown by `packaging/android/SignInWindow.java`.

use std::{
    sync::atomic::{AtomicI32, Ordering},
    thread,
};

use jni::{
    JNIEnv,
    objects::{JObject, JString},
};

use super::{Answer, Page};
use crate::desktop::android::{app_class, with_application};

const CLASS: &str = "SignInWindow";

/// Closes the window, or keeps it from opening, when dropped.
#[derive(Debug)]
pub(super) struct Handle(i32);

impl Drop for Handle {
    fn drop(&mut self) {
        let id = self.0;
        let closed = with_application(|env, application| {
            let class = app_class(env, application, CLASS)?;
            env.call_static_method(class, "close", "(I)V", &[id.into()])?;
            Ok(())
        });
        if let Err(error) = closed {
            tracing::warn!("sign-in window not closed: {error}");
        }
    }
}

pub(super) fn available() -> bool {
    true
}

/// Shows the page from a worker; `done` gets `None` when it was closed without an answer.
pub(super) fn open(page: Page, done: impl FnOnce(Option<Answer>) + Send + 'static) -> Handle {
    // Java treats every number up to the last closed one as closed.
    static NEXT_ID: AtomicI32 = AtomicI32::new(1);
    let id = NEXT_ID.fetch_add(1, Ordering::Relaxed);
    thread::spawn(move || {
        let shown = with_application(|env, application| show(env, application, id, &page));
        done(shown.unwrap_or_else(|error| {
            tracing::warn!("sign-in window failed; using a code: {error}");
            Some(Answer::UseCode)
        }));
    });
    Handle(id)
}

/// Blocks until the window is done; it returns the redirect, an empty string once closed, or null
/// when this device cannot show the page.
fn show(
    env: &mut JNIEnv,
    application: &JObject,
    id: i32,
    page: &Page,
) -> Result<Option<Answer>, jni::errors::Error> {
    let class = app_class(env, application, CLASS)?;
    let authorize = env.new_string(&page.authorize_url)?;
    let redirect = env.new_string(&page.redirect_uri)?;
    let answer = env
        .call_static_method(
            class,
            "show",
            "(ILjava/lang/String;Ljava/lang/String;)Ljava/lang/String;",
            &[id.into(), (&authorize).into(), (&redirect).into()],
        )?
        .l()?;
    if answer.is_null() {
        return Ok(Some(Answer::UseCode));
    }
    let answer: String = env.get_string(&JString::from(answer))?.into();
    Ok((!answer.is_empty()).then_some(Answer::Redirect(answer)))
}
