use gpui_kit::App;

use crate::{composition::composition, sources::accounts::Kind};

pub(super) fn for_account(kind: Kind, cx: &App) -> Vec<(&'static str, &'static str)> {
    composition(cx)
        .model(kind)
        .map(|provider| provider.models())
        .unwrap_or_default()
}

pub fn default_model(kind: Kind, cx: &App) -> String {
    for_account(kind, cx)
        .first()
        .map_or_else(String::new, |(id, _)| (*id).to_owned())
}

pub(super) fn name(kind: Kind, model: &str, cx: &App) -> String {
    for_account(kind, cx)
        .into_iter()
        .find(|(id, _)| *id == model)
        .map_or(model, |(_, name)| name)
        .to_owned()
}
