use gpui_kit::*;

pub struct KeyList {
    pub focus: FocusHandle,
    pub scroll: ScrollHandle,
    pub cursor: usize,
}

impl KeyList {
    pub fn new(cx: &mut App) -> Self {
        Self {
            focus: cx.focus_handle(),
            scroll: ScrollHandle::default(),
            cursor: 0,
        }
    }

    pub fn reset(&mut self) {
        self.cursor = 0;
        self.scroll.set_offset(Default::default());
    }

    pub fn has_keyboard(&self, window: &Window, cx: &App) -> bool {
        self.focus.is_focused(window) || self.focus.contains_focused(window, cx)
    }
}
