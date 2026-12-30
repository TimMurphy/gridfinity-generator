//! Quitting on macOS.

use objc2::{MainThreadMarker, sel};
use objc2_app_kit::NSApplication;

/// Makes **Quit** in the app's menu, and so Command+Q, close the window. Otherwise it
/// would stop the app at once, without asking about changes that are not saved.
pub fn ask_first() {
    let Some(main_thread) = MainThreadMarker::new() else {
        return;
    };
    let app = NSApplication::sharedApplication(main_thread);
    let menu = app
        .mainMenu()
        .and_then(|menu| menu.itemAtIndex(0)?.submenu());
    let (Some(menu), Some(window)) = (menu, app.windows().firstObject()) else {
        return;
    };
    let items = (0..menu.numberOfItems()).filter_map(|i| menu.itemAtIndex(i));
    for item in items {
        if item.action() == Some(sel!(terminate:)) {
            // SAFETY: every window has this method, which takes the sender. The item does
            // nothing once the window is gone.
            unsafe {
                item.setTarget(Some(&window));
                item.setAction(Some(sel!(performClose:)));
            }
        }
    }
}
