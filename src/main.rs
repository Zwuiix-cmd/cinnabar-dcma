fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    #[cfg(target_os = "linux")]
    if args[0] == mini::web_sign_in::WINDOW_FLAG { std::process::exit(mini::web_sign_in::run_window()); }
    tracing_subscriber::fmt().with_writer(std::io::stderr).init();
    let run = move || for pair in args.chunks(2) { println!("{}", mini::drive(&pair[0], &pair[1])); };
    #[cfg(not(target_os = "macos"))]
    run();
    #[cfg(target_os = "macos")]
    {
        use objc2::{MainThreadMarker, MainThreadOnly};
        use objc2_app_kit::*;
        use objc2_foundation::{NSPoint, NSRect, NSSize};
        let mtm = MainThreadMarker::new().unwrap();
        let app = NSApplication::sharedApplication(mtm);
        app.setActivationPolicy(NSApplicationActivationPolicy::Regular);
        let window = unsafe { NSWindow::initWithContentRect_styleMask_backing_defer(NSWindow::alloc(mtm), NSRect::new(NSPoint::new(100., 100.), NSSize::new(900., 600.)), NSWindowStyleMask::Titled, NSBackingStoreType::Buffered, false) };
        window.makeKeyAndOrderFront(None);
        std::thread::spawn(move || { std::thread::sleep(std::time::Duration::from_secs(1)); run(); std::process::exit(0) });
        app.run();
    }
}
