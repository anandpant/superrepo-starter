use std::{
    ffi::OsStr,
    fs, io,
    path::{Path, PathBuf},
};

use super::*;
use crate::app::theme::QueryTabStyle as _;
use crate::plain_errors::short_path;
use anyhow::{Context as _, ensure};
use gpui_kit::{
    base::input::Escape,
    component::{WindowExt as _, notification::Notification},
};

pub(super) struct TabRename {
    input: Entity<InputState>,
    _events: Subscription,
}

fn is_sql(path: &Path) -> bool {
    path.extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("sql"))
}

fn sql_path(path: &Path) -> PathBuf {
    if is_sql(path) {
        path.to_owned()
    } else {
        path.with_added_extension("sql")
    }
}

fn resolve(path: &Path) -> anyhow::Result<PathBuf> {
    let path = std::path::absolute(path)?;
    let path = match path.canonicalize() {
        Err(e) if e.kind() == io::ErrorKind::NotFound => {
            let name = path.file_name().ok_or(e)?;
            path.parent().unwrap().canonicalize()?.join(name)
        }
        result => result?,
    };
    ensure!(
        path.to_str().is_some(),
        "Choose a filename that can be stored in the UTF-8 session"
    );
    Ok(path)
}

impl MallardWindow {
    fn tab_for_path(&self, path: &Path, cx: &App) -> Option<usize> {
        self.tabs.iter().position(|tab| {
            tab.read(cx)
                .file
                .as_ref()
                .is_some_and(|file| file.path == path)
        })
    }

    pub(super) fn open_query_files(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let picker = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: true,
            prompt: Some("Open SQL files".into()),
        });
        cx.spawn_in(window, async move |this, cx| {
            let Ok(response) = picker.await else { return };
            _ = this.update_in(cx, |this, window, cx| match response {
                Ok(Some(paths)) => {
                    for path in paths {
                        if let Err(e) = this.open_file(&path, window, cx) {
                            window.push_notification(
                                Notification::error(format!(
                                    "Couldn’t open {}: {e}",
                                    short_path(&path)
                                )),
                                cx,
                            );
                        }
                    }
                }
                Err(e) => window.push_notification(Notification::error(e.to_string()), cx),
                Ok(None) => {}
            });
        })
        .detach();
    }

    fn open_file(
        &mut self,
        path: &Path,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> anyhow::Result<()> {
        ensure!(is_sql(path), "Choose a .sql file");
        let path = resolve(path)?;
        if let Some(ix) = self.tab_for_path(&path, cx) {
            self.select_tab(ix, window, cx);
        } else {
            let sql = fs::read_to_string(&path)?;
            self.new_tab(&sql, window, cx);
            self.active_tab().update(cx, |tab, cx| {
                let text = tab.editor.read(cx).text().clone();
                tab.attach_file(path, Some(text), cx);
            });
        }
        Ok(())
    }

    pub(super) fn save_query(
        &mut self,
        save_as: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let tab = self.active_tab().clone();
        let query = tab.read(cx);
        let path = query.file.as_ref().map(|f| f.path.clone());
        if !save_as && let Some(path) = path.as_ref() {
            return self.save_query_to(&tab, path, window, cx);
        }
        let dir = path
            .as_deref()
            .and_then(Path::parent)
            .map(Path::to_owned)
            .or_else(dirs::document_dir)
            .or_else(dirs::home_dir)
            .unwrap_or_else(|| ".".into());
        let name = sql_path(Path::new(query.title.as_ref()));
        let picker = cx.prompt_for_new_path(&dir, name.file_name().and_then(OsStr::to_str));
        cx.spawn_in(window, async move |this, cx| {
            let Ok(response) = picker.await else { return };
            _ = this.update_in(cx, |this, window, cx| match response {
                Ok(Some(path)) if this.tabs.contains(&tab) => {
                    this.save_query_to(&tab, &path, window, cx)
                }
                Err(e) => window.push_notification(Notification::error(e.to_string()), cx),
                _ => {}
            });
        })
        .detach();
    }

    pub fn save_query_to(
        &mut self,
        tab: &Entity<QueryTab>,
        path: &Path,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let result = (|| -> anyhow::Result<()> {
            let current = tab
                .read(cx)
                .file
                .as_ref()
                .is_some_and(|file| file.path == path);
            let name = if current {
                path.to_owned()
            } else {
                sql_path(path)
            };
            let dest = resolve(&name)?;
            ensure!(
                self.tab_for_path(&dest, cx)
                    .is_none_or(|ix| &self.tabs[ix] == tab),
                "This file is open in another tab"
            );
            let text = tab.read(cx).editor.read(cx).text().clone();
            let mut temp =
                crate::workbench::file_mode::temp_in(dest.parent().context("Choose a filename")?)?;
            crate::workbench::file_mode::keep_mode(&temp, &dest)?;
            text.write_to(temp.as_file_mut())?;
            if name == path {
                temp.persist(&dest)?;
            } else {
                temp.persist_noclobber(&dest).with_context(|| {
                    format!("Choose {} explicitly to replace it", name.display())
                })?;
            }
            tab.update(cx, |tab, cx| tab.attach_file(dest, Some(text), cx));
            self.save_soon(cx);
            Ok(())
        })();
        if let Err(e) = result {
            window.push_notification(
                Notification::error(format!("Couldn’t save {}: {e:#}", short_path(path))),
                cx,
            );
        }
    }

    pub(super) fn start_rename(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let title = self.active_tab().read(cx).title.clone();
        let input = cx.new(|cx| InputState::new(window, cx).default_value(title));
        input.update(cx, |input, cx| {
            input.focus(window, cx);
            input.select_all(window, cx);
        });
        let events = cx.subscribe_in(
            &input,
            window,
            |this, input, event, window, cx| match event {
                InputEvent::PressEnter { .. } => {
                    let value = input.read(cx).value();
                    match this.rename(value.trim(), cx) {
                        Ok(()) => this.end_rename(window, cx),
                        Err(e) => {
                            window.push_notification(Notification::error(format!("{e:#}")), cx)
                        }
                    }
                }
                InputEvent::Blur => {
                    this.renaming = None;
                    cx.notify();
                }
                _ => {}
            },
        );
        self.renaming = Some(TabRename {
            input,
            _events: events,
        });
        cx.notify();
    }

    fn end_rename(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.renaming = None;
        self.focus_active(window, cx);
        cx.notify();
    }

    fn rename(&mut self, name: &str, cx: &mut Context<Self>) -> anyhow::Result<()> {
        ensure!(
            Path::new(name).file_name() == Some(OsStr::new(name)),
            "Enter a filename without a directory"
        );
        let tab = self.active_tab().clone();
        if let Some(file) = &tab.read(cx).file {
            let name = sql_path(Path::new(name));
            let dest = file.path.with_file_name(&name);
            if dest != file.path {
                ensure!(
                    self.tab_for_path(&dest, cx).is_none(),
                    "{} is open in another tab",
                    name.display()
                );
                if let Err(e) = rename_file(&file.path, &dest) {
                    ensure!(
                        e.kind() != io::ErrorKind::AlreadyExists,
                        "{} already exists",
                        name.display()
                    );
                    return Err(e)
                        .with_context(|| format!("Couldn’t rename {}", file.path.display()));
                }
                let contents = file.contents.clone();
                tab.update(cx, |tab, cx| tab.attach_file(dest, contents, cx));
            }
        } else {
            tab.update(cx, |tab, cx| {
                tab.title = name.to_owned().into();
                cx.notify();
            });
        }
        self.save_soon(cx);
        Ok(())
    }

    pub(super) fn render_tabs(
        &mut self,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let run = if self.active_tab().read(cx).is_running() {
            Command::CancelRun
                .button("cancel")
                .secondary_button()
                .icon(IconName::Square)
                .accessibility_label("Cancel query")
                .tooltip(Command::CancelRun.hint())
        } else {
            Command::Run
                .button("run")
                .primary_button()
                .icon(IconName::Play)
                .tooltip(Command::Run.hint_for("Run the selection, or everything"))
        };
        let overflow = self.tab_scroll.max_offset().x;
        if overflow > self.tab_overflow {
            self.tab_scroll.scroll_to_item(self.active);
        }
        let menu_width = window.rem_size() * 1.25;
        self.tab_overflow = if self.tab_overflow > px(0.) && overflow <= menu_width {
            px(0.)
        } else {
            overflow
        };
        let tabs = self.tabs.iter().enumerate().map(|(ix, tab)| {
            let tab = tab.read(cx);
            let rename = self.renaming.as_ref().filter(|_| ix == self.active);
            let item = Tab::new();
            let item = if let Some(rename) = rename {
                item.aria_label(tab.title.clone()).child(
                    div()
                        .id("tab-rename")
                        .test_support()
                        .w(px(176.))
                        .capture_action(cx.listener(|this, _: &Escape, window, cx| {
                            cx.stop_propagation();
                            this.end_rename(window, cx);
                        }))
                        .child(Input::new(&rename.input).small()),
                )
            } else {
                item.label(tab.title.clone()).on_click(cx.listener(
                    move |this, event: &ClickEvent, window, cx| {
                        this.select_tab(ix, window, cx);
                        if event.click_count() == 2 {
                            this.start_rename(window, cx);
                        }
                    },
                ))
            };
            item.on_mouse_down(
                MouseButton::Right,
                cx.listener(move |this, event: &MouseDownEvent, window, cx| {
                    cx.stop_propagation();
                    this.open_tab_menu(ix, event.position, window, cx);
                }),
            )
            .when(tab.dirty, |item| {
                item.aria_label(format!("{} (unsaved edits)", tab.title))
                    .child(
                        div()
                            .id(("unsaved", ix))
                            .test_support()
                            .ml_1p5()
                            .size(px(7.))
                            .rounded_full()
                            .bg(tokens(cx).accent()),
                    )
            })
            .suffix(
                Button::new(("close", ix))
                    .inline_button()
                    .icon(IconName::Close)
                    .tooltip(if ix == self.active {
                        Command::CloseTab(None).hint()
                    } else {
                        "Close tab".into()
                    })
                    .on_click(cx.listener(move |this, _, window, cx| {
                        cx.stop_propagation();
                        this.execute(&Command::CloseTab(Some(ix)), window, cx)
                    })),
            )
            .tooltip(crate::app::layout::full_text(
                keys::TAB_NUMBERS
                    .get(ix)
                    .filter(|_| ix != self.active)
                    .map_or_else(|| tab.title.to_string(), |&key| keys::hint(&tab.title, key)),
            ))
            .query_tab(ix == self.active, cx)
        });
        TabBar::new("queries")
            .max_width(px(200.))
            .track_scroll(&self.tab_scroll)
            .menu(self.tab_overflow > px(0.))
            .selected_index(self.active)
            .children(tabs)
            .suffix(
                h_flex()
                    .gap_1()
                    .pr_2()
                    .child(
                        Button::new("new-query")
                            .inline_button()
                            .icon(IconName::Plus)
                            .accessibility_label(Command::NewTab.control_label())
                            .tooltip(Command::NewTab.hint())
                            .on_click(Command::NewTab.on_click()),
                    )
                    .child(run.w(px(68.))),
            )
    }
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
fn rename_file(from: &Path, to: &Path) -> io::Result<()> {
    use rustix::fs::{CWD, RenameFlags, renameat_with};
    Ok(renameat_with(CWD, from, CWD, to, RenameFlags::NOREPLACE)?)
}

#[cfg(not(any(target_os = "linux", target_os = "macos")))]
fn rename_file(from: &Path, to: &Path) -> io::Result<()> {
    fs::hard_link(from, to)?;
    if let Err(error) = fs::remove_file(from) {
        fs::remove_file(to)?;
        return Err(error);
    }
    Ok(())
}
