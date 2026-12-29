use super::{
    commands::{PALETTE_COMMANDS, QUIT_LABEL, Quit},
    *,
};
use Command::*;
use gpui_kit::{
    base::{actions::Cancel, input},
    component::{
        Disableable as _, WindowExt as _,
        command::{Command as Palette, CommandItem, CommandState},
    },
};

impl MallardWindow {
    fn palette_targets(&self, cx: &App) -> Vec<CommandItem> {
        let mut items = Vec::new();
        let tab = self.tabs.get(self.active).map(|tab| tab.read(cx));
        let mut add = |label: String, command| {
            items.push(CommandItem::new().label(label).action(Box::new(command)));
        };
        if let Some((_, issue)) = self.session_error.as_ref() {
            for entry in issue.actions() {
                add(entry.palette.into(), entry.command);
            }
        }
        for feature in &self.features {
            for (label, command) in feature.palette(cx) {
                add(label, command);
            }
        }
        if let Some(tab) = tab
            && let Some(problem) = &tab.shown_grid().read(cx).delegate().notice
        {
            add(problem.label.into(), problem.command.clone());
        }
        for (ix, tab) in self.tabs.iter().enumerate() {
            let title = &tab.read(cx).title;
            add(format!("Switch to {title}"), SelectTab(ix));
            if ix != self.active {
                add(format!("Close {title}"), CloseTab(Some(ix)));
            }
        }
        if let Some(tab) = tab {
            for ix in 0..tab.param_count {
                add(format!("Edit parameter ${}", ix + 1), Parameter(ix));
            }
            for (ix, header) in tab
                .shown_grid()
                .read(cx)
                .headers(cx)
                .into_iter()
                .enumerate()
            {
                add(
                    format!("Select column · {header}"),
                    SelectColumn(ix, header.into()),
                );
            }
        }
        for query in &self.saved_queries {
            add(
                format!("Open saved query · {}", query.title),
                OpenSql(query.sql.into()),
            );
        }
        for ran in &self.history {
            add(
                format!("Open from history · {}", ran.first_line()),
                OpenSql(ran.sql.clone().into()),
            );
        }
        for location in self.source_picker.read(cx).others() {
            let address = location.address();
            add(
                format!("Switch to · {address}"),
                SwitchSource(location.clone()),
            );
            add(
                format!("Remove source · {address}"),
                RemoveSource(location.clone()),
            );
        }
        if let Some(tab) = tab {
            editor_commands(&mut items, tab.editor.read(cx), cx);
        }
        items.push(CommandItem::new().label(QUIT_LABEL).action(Box::new(Quit)));
        items
    }

    pub(super) fn open_palette(&self, window: &mut Window, cx: &mut Context<Self>) {
        let state = cx.new(|cx| CommandState::new(window, cx));
        let view = cx.entity();
        let targets = self.palette_targets(cx);
        window.open_dialog(cx, move |dialog, window, cx| {
            let active = view.read(cx);
            let registered = super::commands::registered();
            let commands = PALETTE_COMMANDS
                .iter()
                .chain(registered.iter())
                .filter(|entry| active.offered(&entry.command, cx))
                .cloned()
                .collect::<Vec<_>>();
            let palette = Palette::new(&state)
                .placeholder("Search commands…")
                .bordered(false)
                .large()
                .max_h(px(340.))
                .highlight_matches(true)
                .items(commands.into_iter().map(|entry| {
                    let cmd = &entry.command;
                    let label = entry.palette;
                    let item = CommandItem::new()
                        .label(label)
                        .action(Box::new(cmd.clone()))
                        .disabled(!active.command_enabled(cmd, window, cx));
                    match cmd {
                        InsertName | SaveSource => item.child(|_, _| {
                            shortcut_row(label, Some(Kbd::label(keys::label("enter"))))
                        }),
                        FilterColumn | Preview
                            if active
                                .selected_row(cx)
                                .is_some_and(|row| row.action().as_ref() == Some(cmd)) =>
                        {
                            item.child(|_, _| {
                                shortcut_row(
                                    label,
                                    Some(Kbd::label(keys::label(keys::CATALOG_ACTION))),
                                )
                            })
                        }
                        ToggleFolder => {
                            item.child(|_, _| shortcut_row(label, Some(Kbd::label("← / →"))))
                        }
                        _ => item,
                    }
                }))
                .items(targets.iter().cloned())
                .empty(|_, _, cx| {
                    div()
                        .id("no-matching-commands")
                        .test_support()
                        .p_3()
                        .text_sm()
                        .text_color(tokens(cx).text_muted())
                        .child("No matching commands")
                });
            dialog
                .w(px(540.))
                .margin_top(px(72.))
                .p_0()
                .close_button(false)
                .child(
                    div()
                        .key_context(CONTEXT)
                        .capture_action(|_: &Cancel, window, cx| {
                            window.close_dialog(cx);
                            cx.stop_propagation();
                        })
                        .on_action({
                            let view = view.clone();
                            move |cmd: &Command, window, cx| {
                                window.close_dialog(cx);
                                if *cmd != OpenPalette {
                                    view.update(cx, |this, cx| this.execute(cmd, window, cx));
                                }
                            }
                        })
                        .child(palette),
                )
        });
    }
}

fn editor_commands(items: &mut Vec<CommandItem>, editor: &input::EditorState, cx: &App) {
    let edits: &[(&str, &dyn Action)] = &[
        ("Undo edit", &input::Undo),
        ("Redo edit", &input::Redo),
        ("Cut selection", &input::Cut),
        ("Copy selection", &input::Copy),
        ("Paste into query", &input::Paste),
        ("Select all query text", &input::SelectAll),
        ("Find in query", &input::Search),
        ("Find and replace", &input::Replace),
        ("Indent selection", &input::Indent),
        ("Outdent selection", &input::Outdent),
    ];
    let mut add = |label: &'static str, action: &dyn Action| {
        let focus = editor.focus_handle(cx);
        let native = action.boxed_clone();
        items.push(
            CommandItem::new()
                .label(label)
                .action(Box::new(Edit(action.name())))
                .child(move |window, _| {
                    shortcut_row(label, Kbd::binding_for_action_in(&*native, &focus, window))
                }),
        );
    };
    for &(label, action) in edits {
        add(label, action);
    }
    if editor.lsp().completion_provider.is_some() {
        add("Show completions", &input::ShowCompletions);
    }
}

fn shortcut_row(label: &'static str, hint: Option<Kbd>) -> impl IntoElement {
    h_flex()
        .w_full()
        .justify_between()
        .child(label)
        .children(hint)
}
