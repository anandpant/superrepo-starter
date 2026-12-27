use std::collections::BTreeMap;

use gpui_kit::{
    component::{
        Disableable as _,
        button::Button,
        h_flex,
        menu::{DropdownMenu as _, PopupMenu, PopupMenuItem},
    },
    *,
};

use super::agents::AgentChoice;
use crate::{
    app::{Command, theme::Controls as _},
    composition::{ModelChoice, composition},
    sources::accounts::Kind,
};

fn for_account(kind: Kind, cx: &App) -> Vec<ModelChoice> {
    composition(cx)
        .model(kind)
        .map(|provider| provider.models())
        .unwrap_or_default()
}

pub fn default_model(kind: Kind, cx: &App) -> String {
    for_account(kind, cx)
        .first()
        .map_or_else(String::new, |model| model.id.to_owned())
}

pub(super) fn picker(
    kind: Kind,
    current: String,
    has_key: bool,
    busy: bool,
    focus: FocusHandle,
    anchor: Anchor,
    cx: &App,
) -> impl IntoElement + use<> {
    let choices = for_account(kind, cx);
    let selected = choices.iter().find(|m| m.id == current);
    let name = selected.map_or_else(|| current.clone(), |m| m.name.to_owned());
    let replace = Command::ReplaceKey(kind);
    let key_label = if has_key {
        replace.control_label().to_owned()
    } else {
        format!("Add {}…", kind.label())
    };
    Button::new("bill-model")
        .secondary_button()
        .accessibility_label(name.clone())
        .children(selected.and_then(|m| m.lab))
        .child(div().min_w_0().truncate().child(name.clone()))
        .max_w(px(180.))
        .dropdown_caret(true)
        .disabled(busy)
        .tooltip(format!("Choose Bill’s model ({name})"))
        .dropdown_menu_with_anchor(anchor, move |mut menu, window, cx| {
            menu = menu
                .action_context(focus.clone())
                .max_h(window.viewport_size().height * 0.6);
            let mut groups = BTreeMap::<_, Vec<_>>::new();
            for model in &choices {
                groups.entry(model.maker).or_default().push(*model);
            }
            let grouped = groups.len() > 1;
            for (maker, group) in groups {
                if grouped {
                    let current = current.clone();
                    menu = menu.submenu(maker, window, cx, move |menu, _, _| {
                        model_items(menu, kind, &current, &group)
                    });
                } else {
                    menu = model_items(menu, kind, &current, &group);
                }
            }
            if grouped {
                menu = menu.separator();
            }
            menu.scrollable(true)
                .menu(key_label.clone(), Box::new(replace.clone()))
        })
}

fn model_items(menu: PopupMenu, kind: Kind, current: &str, choices: &[ModelChoice]) -> PopupMenu {
    choices
        .iter()
        .copied()
        .fold(menu.scrollable(true).max_w(px(460.)), |menu, model| {
            let name = if model.experimental {
                format!("{} (experimental)", model.name)
            } else {
                model.name.to_owned()
            };
            let label = name.clone();
            menu.item(
                PopupMenuItem::element(move |_, _| {
                    h_flex().gap_2().children(model.lab).child(label.clone())
                })
                .accessibility_label(name)
                .checked(model.id == current)
                .action(Box::new(Command::ChooseAgent(AgentChoice::Bill {
                    account: kind,
                    model: model.id.to_owned(),
                }))),
            )
        })
}
