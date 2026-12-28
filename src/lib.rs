#![allow(dead_code)]
#[path = "real/web_sign_in/mod.rs"]
pub mod web_sign_in;
#[cfg(target_os = "android")]
pub mod desktop { #[path = "../real/android_desktop.rs"] pub(crate) mod android; }
pub mod lifecycle { pub mod children {
    use std::process::*;
    pub struct Spawned(std::sync::Mutex<Child>);
    pub fn spawn(c: &mut Command) -> std::io::Result<Spawned> { c.spawn().map(|c| Spawned(c.into())) }
    impl Spawned {
        pub fn take_stdin(&self) -> Option<ChildStdin> { self.0.lock().unwrap().stdin.take() }
        pub fn take_stdout(&self) -> Option<ChildStdout> { self.0.lock().unwrap().stdout.take() }
        pub fn wait(&self) -> Option<ExitStatus> { self.0.lock().unwrap().wait().ok() }
    }
} }

use std::{io::Write, sync::mpsc, time::Duration};
/// Reports what the core's stdin would have received: its bytes, then its end.
struct Stdin(Vec<u8>, mpsc::Sender<String>);
impl Write for Stdin {
    fn write(&mut self, b: &[u8]) -> std::io::Result<usize> { self.0.extend(b); Ok(b.len()) }
    fn flush(&mut self) -> std::io::Result<()> { Ok(()) }
}
impl Drop for Stdin { fn drop(&mut self) { let _ = self.1.send(String::from_utf8_lossy(&self.0).trim().to_owned()); } }

/// `wait`: until answered. `drop`: closes from this side after 8 s. `early`: closes at once.
pub fn drive(mode: &str, url: &str) -> String {
    let (s, r) = mpsc::channel();
    let page = web_sign_in::Page::raw(url.into(), "ms-xal-0000000048183522://auth".into());
    let window = web_sign_in::open(page, Stdin(vec![], s));
    let answer = match mode {
        "wait" => r.recv_timeout(Duration::from_secs(60)),
        _ => {
            if mode == "drop" {
                if let Ok(a) = r.recv_timeout(Duration::from_secs(20)) { return format!("RESULT {mode} EARLY-ANSWER [{a}]"); }
            }
            drop(window);
            r.recv_timeout(Duration::from_secs(15))
        }
    };
    format!("RESULT {mode} [{}]", answer.unwrap_or_else(|_| "TIMEOUT".into()))
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn mini_drive(mode: *const std::ffi::c_char, url: *const std::ffi::c_char, out: extern "C" fn(*const std::ffi::c_char)) {
    let s = |p| unsafe { std::ffi::CStr::from_ptr(p) }.to_str().unwrap().to_owned();
    let result = std::ffi::CString::new(drive(&s(mode), &s(url))).unwrap();
    out(result.as_ptr());
}

#[cfg(target_os = "android")]
#[unsafe(no_mangle)]
pub extern "system" fn Java_app_cinnabar_probe_ProbeActivity_drive<'a>(mut env: jni::JNIEnv<'a>, _c: jni::objects::JClass<'a>, app: jni::objects::JObject<'a>, mode: jni::objects::JString<'a>, url: jni::objects::JString<'a>) -> jni::objects::JString<'a> {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        let app = env.new_global_ref(&app).unwrap();
        unsafe { ndk_context::initialize_android_context(env.get_java_vm().unwrap().get_java_vm_pointer().cast(), app.as_raw().cast()) };
        std::mem::forget(app);
    });
    let mode: String = env.get_string(&mode).unwrap().into();
    let url: String = env.get_string(&url).unwrap().into();
    let result = drive(&mode, &url);
    env.new_string(result).unwrap()
}
