use gpui_kit::{App, ElementId, SharedString, Styled as _, component::text::TextView};
use url::Url;

pub(crate) fn answer(id: impl Into<ElementId>, markdown: impl Into<SharedString>) -> TextView {
    TextView::markdown(id, markdown)
        .selectable(true)
        .text_sm()
        .on_link_click(|url, _, _, cx| open_web_link(url, cx))
}

pub(crate) fn open_web_link(link: &str, cx: &App) {
    if let Ok(url) = Url::parse(link)
        && matches!(url.scheme(), "http" | "https")
    {
        cx.open_url(url.as_str());
    }
}
