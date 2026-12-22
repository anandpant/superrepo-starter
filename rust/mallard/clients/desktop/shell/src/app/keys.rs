use gpui_kit::{Keystroke, component::kbd::Kbd};

macro_rules! primary {
    ($key:literal) => {
        if cfg!(target_os = "macos") {
            concat!("cmd-", $key)
        } else {
            concat!("ctrl-", $key)
        }
    };
}

pub const ASK: &str = primary!("l");
pub const PALETTE: &str = primary!("k");
pub const RUN: &str = primary!("enter");
pub const LAST_RUN: &str = primary!("alt-enter");
pub const CATALOG_ACTION: &str = "alt-enter";
pub const OTHER_SOURCE: &str = primary!("alt-s");
pub const CANCEL: &str = primary!("shift-enter");
pub const NEW_QUERY: &str = primary!("t");
pub const OPEN_QUERY: &str = primary!("o");
pub const SAVE_QUERY: &str = primary!("s");
pub const SAVE_QUERY_AS: &str = primary!("shift-s");
pub const RENAME_QUERY: &str = "f2";
pub const DUPLICATE_QUERY: &str = primary!("shift-d");
pub const CLOSE_OTHERS: &str = primary!("alt-w");
pub const CLOSE_QUERY: &str = primary!("w");
pub const REOPEN_QUERY: &str = primary!("shift-t");
pub const NEXT_TAB: &str = "ctrl-tab";
pub const PREVIOUS_TAB: &str = "ctrl-shift-tab";
pub const SEARCH_CATALOG: &str = primary!("shift-f");
pub const HISTORY: &str = primary!("shift-h");
pub const SOURCES: &str = primary!(",");
pub const EXPORT: &str = primary!("shift-e");
pub const INSPECT: &str = primary!("i");
pub const COPY: &str = primary!("c");
pub const COPY_VALUE: &str = primary!("shift-c");
pub const TAB_NUMBERS: [&str; 9] = [
    primary!("1"),
    primary!("2"),
    primary!("3"),
    primary!("4"),
    primary!("5"),
    primary!("6"),
    primary!("7"),
    primary!("8"),
    primary!("9"),
];
pub const QUIT: &str = primary!("q");

pub fn label(keys: &'static str) -> String {
    Kbd::format(&Keystroke::parse(keys).expect("a valid shortcut"))
}

pub fn hint(text: &str, keys: &'static str) -> String {
    format!("{text} ({})", label(keys))
}
