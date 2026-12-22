use super::window::commands::{Command::OpenPalette, QUIT_LABEL, Quit};
use gpui_kit::{base::input, *};

actions!(
    mallard_desktop,
    [About, Hide, HideOthers, ShowAll, Minimize, Zoom]
);

pub(super) fn init(cx: &mut App) {
    #[cfg(target_os = "macos")]
    {
        cx.on_action(|_: &Hide, cx| cx.hide());
        cx.on_action(|_: &HideOthers, cx| cx.hide_other_apps());
        cx.on_action(|_: &ShowAll, cx| cx.unhide_other_apps());
        cx.on_action(|_: &About, _| standard_about_panel());
    }
    #[cfg(target_os = "macos")]
    cx.bind_keys([
        KeyBinding::new("cmd-h", Hide, None),
        KeyBinding::new("cmd-alt-h", HideOthers, None),
        KeyBinding::new("cmd-m", Minimize, None),
    ]);
    cx.set_menus(menus());
}

fn menus() -> Vec<Menu> {
    let palette = MenuItem::action(OpenPalette.definition().palette, OpenPalette);
    let quit = MenuItem::action(QUIT_LABEL, Quit);
    if !cfg!(target_os = "macos") {
        return vec![Menu::new("Mallard").items([palette, MenuItem::separator(), quit])];
    }
    vec![
        Menu::new("Mallard").items([
            MenuItem::action("About Mallard", About),
            MenuItem::separator(),
            palette,
            MenuItem::separator(),
            MenuItem::os_submenu("Services", SystemMenuType::Services),
            MenuItem::separator(),
            MenuItem::action("Hide Mallard", Hide),
            MenuItem::action("Hide Others", HideOthers),
            MenuItem::action("Show All", ShowAll),
            MenuItem::separator(),
            quit,
        ]),
        Menu::new("Edit").items([
            MenuItem::os_action("Undo", input::Undo, OsAction::Undo),
            MenuItem::os_action("Redo", input::Redo, OsAction::Redo),
            MenuItem::separator(),
            MenuItem::os_action("Cut", input::Cut, OsAction::Cut),
            MenuItem::os_action("Copy", input::Copy, OsAction::Copy),
            MenuItem::os_action("Paste", input::Paste, OsAction::Paste),
            MenuItem::os_action("Select All", input::SelectAll, OsAction::SelectAll),
        ]),
        Menu::new("Window").items([
            MenuItem::action("Minimize", Minimize),
            MenuItem::action("Zoom", Zoom),
        ]),
    ]
}

#[cfg(target_os = "macos")]
fn standard_about_panel() {
    use objc2_app_kit::NSApplication;
    use objc2_foundation::MainThreadMarker;
    let main = MainThreadMarker::new().expect("GPUI handles actions on the main thread");
    NSApplication::sharedApplication(main).orderFrontStandardAboutPanel(None);
}
