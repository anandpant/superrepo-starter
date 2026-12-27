use gpui_kit::{component::tooltip::Tooltip, *};

pub const WORK_MIN: Pixels = px(440.);
pub const TITLE_BAR_HEIGHT: Pixels = px(49.);
pub const STATUS_HEIGHT: Pixels = px(38.);
pub const RESULTS_MIN_HEIGHT: Pixels = px(160.);
pub const GRID_MIN_WIDTH: Pixels = px(160.);
pub const INSPECTOR_MIN_WIDTH: Pixels = px(220.);

pub fn full_text(text: impl Into<SharedString>) -> impl Fn(&mut Window, &mut App) -> AnyView {
    let text = text.into();
    move |window, cx| Tooltip::new(text.clone()).build(window, cx)
}
