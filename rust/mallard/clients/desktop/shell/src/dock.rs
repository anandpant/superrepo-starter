use objc2_app_kit::{NSApplication, NSImage};
use objc2_foundation::{MainThreadMarker, NSBundle, NSData};

pub(crate) fn set_unbundled_icon() {
    if NSBundle::mainBundle().bundleIdentifier().is_some() {
        return;
    }
    let main = MainThreadMarker::new().expect("GPUI starts on the main thread");
    let data = NSData::with_bytes(include_bytes!("../icon/AppIcon.icns"));
    let icon = NSImage::initWithData(main.alloc(), &data).expect("bundled Mallard icon");
    // SAFETY: the main thread owns the application and holds a live NSImage for the setter.
    unsafe { NSApplication::sharedApplication(main).setApplicationIconImage(Some(&icon)) };
}
