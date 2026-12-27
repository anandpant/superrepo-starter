use std::{path::PathBuf, rc::Rc};

use gpui_kit::{
    TestSupportExt as _,
    component::{
        Disableable as _, Icon, IconName, Sizable as _,
        button::{Button, ButtonVariants as _},
        h_flex,
        input::{Input, InputEvent, InputState},
        list::ListItem,
        popover::Popover,
        scroll::ScrollableElement as _,
        v_flex,
    },
    prelude::FluentBuilder as _,
    *,
};
use mallard_source::{Location, SourceRef};

use crate::{
    app::{
        Command, keys,
        theme::{Controls as _, tokens},
    },
    composition::{AddForm, Connector, composition},
    sources::accounts::Account,
};

pub enum SourcePickerEvent {
    Switch(Location),
    Remove(Location),
    Changed,
    Connect(&'static str),
    Connected {
        source: SourceRef,
        account: Account,
        switch: bool,
    },
}

impl EventEmitter<SourcePickerEvent> for SourcePicker {}

pub struct SourcePicker {
    pub sources: Vec<Location>,
    pub open: bool,
    pub form: Option<Form>,
    pub opening: Option<Opening>,
    current: Location,
}

pub struct Form {
    pub kind: &'static str,
    pub address: Entity<InputState>,
    pub token: Option<Entity<InputState>>,
    pub error: Option<SharedString>,
    updating: bool,
    submitted: String,
    pub(crate) check_task: Option<Task<()>>,
    _enter: Vec<Subscription>,
}

pub struct Opening {
    pub error: Option<SharedString>,
    pub(crate) check_task: Option<Task<()>>,
}

pub fn icon(location: &Location, cx: &App) -> gpui_kit::assets::IconName {
    composition(cx)
        .connector(location.kind())
        .map_or(gpui_kit::assets::IconName::Database, |c| c.icon())
}

fn connector(kind: &str, cx: &App) -> Option<Rc<dyn Connector>> {
    composition(cx).connector(kind).cloned()
}

impl SourcePicker {
    pub(crate) fn new(sources: Vec<Location>, current: Location) -> Self {
        Self {
            sources,
            open: false,
            form: None,
            opening: None,
            current,
        }
    }

    pub(crate) fn has_current(&self) -> bool {
        self.sources.contains(&self.current)
    }

    pub(crate) fn location_for(&self, account: &Account, cx: &App) -> Option<Location> {
        let comp = composition(cx);
        self.sources
            .iter()
            .find(|s| comp.account(s).as_ref() == Some(account))
            .cloned()
    }

    pub(crate) fn set_current(&mut self, current: Location, cx: &mut Context<Self>) {
        if !self.sources.contains(&current) {
            self.sources.push(current.clone());
            cx.emit(SourcePickerEvent::Changed);
        }
        self.current = current;
        cx.notify();
    }

    pub(crate) fn toggle(&mut self, cx: &mut Context<Self>) {
        self.open = !self.open;
        self.reset();
        cx.notify();
    }

    pub fn close(&mut self, cx: &mut Context<Self>) {
        self.open = false;
        self.reset();
        cx.notify();
    }

    fn reset(&mut self) {
        self.form = None;
        self.opening = None;
    }

    pub fn form_kind(&self) -> Option<&'static str> {
        self.form.as_ref().map(|form| form.kind)
    }

    pub fn start(&mut self, kind: &'static str, window: &mut Window, cx: &mut Context<Self>) {
        let Some(connector) = connector(kind, cx) else {
            return;
        };
        match connector.form() {
            AddForm::Address { .. } => self.show_form(kind, None, None, window, cx),
            AddForm::File => self.choose_file(kind, window, cx),
            AddForm::Token { .. }
                if self.has_current() && self.sources.iter().any(|s| s.kind() == kind) =>
            {
                self.show_form(kind, None, None, window, cx)
            }
            AddForm::Token { .. } => cx.emit(SourcePickerEvent::Connect(kind)),
        }
    }

    pub fn connect_with(
        &mut self,
        kind: &'static str,
        account: Option<Account>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(connector) = connector(kind, cx) else {
            return;
        };
        let Some((account, address)) = account.and_then(|account| {
            let address = account.address()?.to_owned();
            Some((account, address))
        }) else {
            self.show_form(kind, None, None, window, cx);
            return;
        };
        let location = Location::new(kind, address.clone());
        if self.sources.contains(&location) {
            cx.emit(SourcePickerEvent::Switch(location));
            return;
        }
        self.show_form(kind, Some(address.clone()), None, window, cx);
        let Some(form) = &mut self.form else {
            return;
        };
        let saved = account.clone();
        let read = cx.background_spawn(async move { saved.secret() });
        form.check_task = Some(cx.spawn_in(window, async move |this, cx| {
            let result = async {
                let Some(secret) = read.await? else {
                    return anyhow::Ok(None);
                };
                let source = connector.open(&address, Some(&secret))?;
                cx.background_spawn(crate::runtime::enter(async move {
                    source.check().await?;
                    Ok(Some(source))
                }))
                .await
            }
            .await;
            _ = this.update(cx, |this, cx| {
                if let Ok(Some(source)) = result {
                    this.close(cx);
                    cx.emit(SourcePickerEvent::Connected {
                        source,
                        account,
                        switch: true,
                    });
                } else if let Some(form) = &mut this.form {
                    form.check_task = None;
                    form.error = result.err().map(|e| format!("{e:#}").into());
                    cx.notify();
                }
            });
        }));
        cx.notify();
    }

    pub(crate) fn ask_to_connect(
        &mut self,
        location: &Location,
        error: Option<SharedString>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(connector) = connector(location.kind(), cx) else {
            return false;
        };
        if !matches!(connector.form(), AddForm::Token { .. }) {
            return false;
        }
        self.show_form(
            connector.kind(),
            Some(location.address().to_owned()),
            error,
            window,
            cx,
        );
        true
    }

    pub(crate) fn update_token(
        &mut self,
        location: &Location,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.ask_to_connect(location, None, window, cx)
            && let Some(form) = &mut self.form
        {
            form.updating = true;
        }
    }

    fn show_form(
        &mut self,
        kind: &'static str,
        address: Option<String>,
        error: Option<SharedString>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(connector) = connector(kind, cx) else {
            return;
        };
        let (placeholder, wants_token) = match connector.form() {
            AddForm::Address { placeholder, .. } => (placeholder, false),
            AddForm::Token { .. } => ("https://…", true),
            AddForm::File => return,
        };
        let focus_now = self.open || !self.has_current() || wants_token;
        self.open = true;
        self.opening = None;
        let typed = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder(placeholder)
                .default_value(address.clone().unwrap_or_default())
        });
        let token = wants_token.then(|| {
            cx.new(|cx| {
                InputState::new(window, cx)
                    .masked(true)
                    .placeholder("Personal access token")
            })
        });
        let focus = match &token {
            Some(token) if address.is_some() => token,
            _ => &typed,
        };
        if focus_now {
            focus.update(cx, |input, cx| input.focus(window, cx));
        }
        let enter = std::iter::once(&typed)
            .chain(token.iter())
            .map(|field| {
                cx.subscribe_in(field, window, |this, field, event, window, cx| {
                    let Some(form) = &mut this.form else {
                        return;
                    };
                    match event {
                        InputEvent::PressEnter { .. } => {
                            if *field == form.address
                                && let Some(token) = &form.token
                            {
                                token.update(cx, |input, cx| input.focus(window, cx));
                            } else {
                                this.submit(window, cx);
                            }
                        }
                        InputEvent::Change => {
                            if form.token.is_none()
                                && field.read(cx).value().as_ref() != form.submitted
                            {
                                form.check_task = None;
                            }
                            form.error = None;
                            cx.notify();
                        }
                        _ => {}
                    }
                })
            })
            .collect();
        self.form = Some(Form {
            kind,
            address: typed,
            token,
            error,
            updating: false,
            submitted: String::new(),
            check_task: None,
            _enter: enter,
        });
        cx.notify();
    }

    pub fn submit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(form) = &mut self.form else {
            return;
        };
        if form.check_task.is_some() {
            return;
        }
        let Some(connector) = composition(cx).connector(form.kind).cloned() else {
            return;
        };
        form.submitted = form.address.read(cx).value().to_string();
        let address = match connector.normalize(&form.submitted) {
            Ok(address) => address,
            Err(e) => {
                form.error = Some(e.to_string().into());
                cx.notify();
                return;
            }
        };
        let location = Location::new(form.kind, address.clone());
        let token = form
            .token
            .as_ref()
            .map(|token| token.read(cx).value().trim().to_owned());
        if token.is_none() && self.sources.contains(&location) {
            cx.emit(SourcePickerEvent::Switch(location));
            return;
        }
        let account = connector.account(&address);
        if let Some(token) = &token
            && token.is_empty()
        {
            form.error = Some(match connector.form() {
                AddForm::Token { account, .. } => format!("Paste your {}.", account.label()).into(),
                _ => "Paste your token.".into(),
            });
            cx.notify();
            return;
        }
        form.error = None;
        let updating = form.updating;
        let check = if let (Some(account), Some(token)) = (account, token) {
            let save = composition(cx).save_key(&account, token, Some(&location));
            cx.background_spawn(async move {
                let (_, source) = save.await?;
                anyhow::Ok(source.map(|source| (source, account)))
            })
        } else {
            let opened = connector.open(&address, None);
            cx.background_spawn(crate::runtime::enter(async move {
                opened?.check().await?;
                Ok(None)
            }))
        };
        form.check_task = Some(cx.spawn_in(window, async move |this, cx| {
            let result = check.await;
            _ = this.update(cx, |this, cx| match result {
                Ok(connected) => {
                    if let Some((source, account)) = connected {
                        this.close(cx);
                        cx.emit(SourcePickerEvent::Connected {
                            source,
                            account,
                            switch: !updating,
                        });
                    } else {
                        cx.emit(SourcePickerEvent::Switch(location));
                    }
                }
                Err(e) => {
                    if let Some(form) = &mut this.form {
                        form.check_task = None;
                        form.error = Some(format!("{e:#}").into());
                    }
                    cx.notify();
                }
            });
        }));
        cx.notify();
    }

    pub(crate) fn can_save(&self) -> bool {
        self.form
            .as_ref()
            .is_some_and(|form| form.check_task.is_none())
    }

    pub(crate) fn others(&self) -> impl Iterator<Item = &Location> {
        self.sources.iter().filter(|s| **s != self.current)
    }

    pub(crate) fn other_source(&self) -> Option<&Location> {
        let [a, b] = self.sources.as_slice() else {
            return None;
        };
        Some(if *a == self.current { b } else { a })
    }

    pub fn remove_source(&mut self, location: &Location, cx: &mut Context<Self>) {
        if *location != self.current {
            self.sources.retain(|s| s != location);
            cx.emit(SourcePickerEvent::Changed);
            cx.notify();
        }
    }

    pub fn choose_file(&mut self, kind: &'static str, window: &mut Window, cx: &mut Context<Self>) {
        let was_open = self.open;
        self.open = true;
        let picker = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some("Open".into()),
        });
        cx.spawn_in(window, async move |this, cx| {
            let Ok(response) = picker.await else { return };
            _ = this.update(cx, |this, cx| match response {
                Ok(Some(paths)) => {
                    if let Some(path) = paths.into_iter().next() {
                        this.open_file(kind, path, cx);
                    }
                }
                Err(e) => {
                    this.open = true;
                    this.opening = Some(Opening {
                        error: Some(e.to_string().into()),
                        check_task: None,
                    });
                    cx.notify();
                }
                Ok(None) => this.open = was_open,
            });
        })
        .detach();
    }

    pub fn open_file(&mut self, kind: &'static str, path: PathBuf, cx: &mut Context<Self>) {
        let Some(connector) = connector(kind, cx) else {
            return;
        };
        let address = path.to_string_lossy().into_owned();
        let location = Location::new(kind, address.clone());
        if self.sources.contains(&location) {
            cx.emit(SourcePickerEvent::Switch(location));
            return;
        }
        self.form = None;
        let opened = connector.open(&address, None);
        let check =
            cx.background_spawn(crate::runtime::enter(async move { opened?.check().await }));
        self.opening = Some(Opening {
            error: None,
            check_task: Some(cx.spawn(async move |this, cx| {
                let result = check.await;
                _ = this.update(cx, |this, cx| match result {
                    Ok(()) => {
                        this.opening = None;
                        cx.emit(SourcePickerEvent::Switch(location));
                    }
                    Err(e) => {
                        this.open = true;
                        this.opening = Some(Opening {
                            error: Some(format!("{e:#}").into()),
                            check_task: None,
                        });
                        cx.notify();
                    }
                });
            })),
        });
        cx.notify();
    }
}

impl Render for SourcePicker {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let view = cx.entity().downgrade();
        if !self.has_current() {
            return self.first_source(cx);
        }
        let comp = composition(cx);
        Popover::new("sources")
            .anchor(Anchor::BottomLeft)
            .open(self.open)
            .when_some(self.form.as_ref(), |menu, form| {
                menu.track_focus(
                    &form
                        .token
                        .as_ref()
                        .unwrap_or(&form.address)
                        .focus_handle(cx),
                )
            })
            .on_open_change({
                let view = view.clone();
                move |open, _, cx| {
                    _ = view.update(cx, |this, cx| {
                        this.open = *open;
                        if !open {
                            this.reset();
                        }
                        cx.notify();
                    });
                }
            })
            .trigger(
                Button::new("source")
                    .secondary_button()
                    .icon(icon(&self.current, cx))
                    .label(comp.name(&self.current))
                    .max_w(px(240.))
                    .dropdown_caret(true)
                    .loading(
                        self.opening
                            .as_ref()
                            .is_some_and(|o| o.check_task.is_some())
                            || self
                                .form
                                .as_ref()
                                .is_some_and(|f| f.token.is_some() && f.check_task.is_some()),
                    )
                    .tooltip(Command::Sources.hint_for(self.current.address())),
            )
            .content(move |_, window, cx| match view.upgrade() {
                Some(this) => this
                    .read(cx)
                    .render_source_menu(this.downgrade(), window, cx),
                None => div().into_any_element(),
            })
            .into_any_element()
    }
}

impl SourcePicker {
    fn first_source(&self, cx: &Context<Self>) -> AnyElement {
        use crate::art::duck::{Duck, DuckArt};

        let theme = tokens(cx);
        let view = cx.entity().downgrade();
        let comp = composition(cx);
        let heading = |label: SharedString| {
            div()
                .text_size(px(26.))
                .font_weight(FontWeight::BOLD)
                .mb_3()
                .child(label)
        };
        let body = v_flex().w(px(380.)).gap_2p5();
        let content = if let Some(form) = &self.form
            && let Some(connector) = comp.connector(form.kind)
        {
            body.child(heading(form_title(connector.as_ref()).into()))
                .child(Self::render_form(form, connector.as_ref(), view, true, cx))
        } else {
            let choices = comp.connectors.iter().map(|connector| {
                let add = connector.add();
                let kind = connector.kind();
                let icon = match add.art {
                    Some(lab) => lab.into_any_element(),
                    None => Icon::new(add.icon)
                        .text_color(theme.accent())
                        .into_any_element(),
                };
                let opening = matches!(connector.form(), AddForm::File)
                    .then_some(self.opening.as_ref())
                    .flatten();
                v_flex()
                    .w_full()
                    .gap_2p5()
                    .child(
                        gpui_kit::base::Button::new(add.id)
                            .accessibility_label(add.first_run)
                            .flex()
                            .items_center()
                            .gap_3()
                            .w_full()
                            .px_5()
                            .py_4()
                            .rounded(px(12.))
                            .bg(theme.panel())
                            .focus_visible(|style| style.bg(theme.hover()))
                            .hover(|style| style.bg(theme.hover()))
                            .on_click(
                                cx.listener(move |this, _, window, cx| {
                                    this.start(kind, window, cx)
                                }),
                            )
                            .child(icon)
                            .child(
                                div()
                                    .flex_1()
                                    .font_weight(FontWeight::MEDIUM)
                                    .child(add.first_run),
                            )
                            .child(
                                Icon::new(IconName::ChevronRight)
                                    .small()
                                    .text_color(theme.text_muted()),
                            ),
                    )
                    .when_some(opening, |el, opening| {
                        el.child(
                            div()
                                .text_sm()
                                .text_color(if opening.error.is_some() {
                                    theme.danger()
                                } else {
                                    theme.text_muted()
                                })
                                .child(opening.error.clone().unwrap_or_else(|| "Opening…".into())),
                        )
                    })
            });
            body.items_center()
                .child(heading("Where is your data?".into()))
                .children(choices)
        };
        v_flex()
            .size_full()
            .items_center()
            .justify_center()
            .gap_5()
            .child(DuckArt::new(Duck::Explore, px(180.), false, 0))
            .child(content)
            .into_any_element()
    }

    fn render_source_menu(&self, view: WeakEntity<Self>, window: &Window, cx: &App) -> AnyElement {
        let theme = tokens(cx);
        let comp = composition(cx);
        if let Some(form) = &self.form
            && let Some(connector) = comp.connector(form.kind)
        {
            return v_flex()
                .w(px(380.))
                .p_2()
                .child(Self::render_form(form, connector.as_ref(), view, false, cx))
                .into_any_element();
        }
        let current_name = comp.name(&self.current);
        let rows = self
            .sources
            .iter()
            .enumerate()
            .map(|(ix, location)| {
                let is_current = *location == self.current;
                let (name, address) = (comp.name(location), location.address().to_owned());
                let (choose, remove, update) = (view.clone(), view.clone(), view.clone());
                let token = comp
                    .connector(location.kind())
                    .is_some_and(|c| matches!(c.form(), AddForm::Token { .. }));
                let mut moves = format!("Remove. Tabs on it move to {current_name}.");
                if token {
                    moves.push_str(" Bill keeps the saved token.");
                }
                let details = v_flex()
                    .id("source-address")
                    .flex_1()
                    .min_w_0()
                    .tooltip(crate::app::layout::full_text(address.clone()))
                    .child(div().text_sm().truncate().child(name.clone()))
                    .child(
                        div()
                            .text_xs()
                            .truncate()
                            .text_color(theme.text_muted())
                            .child(address.clone()),
                    );
                ListItem::new(("source", ix))
                    .confirmed(is_current)
                    .when(is_current, |item| item.check_icon(IconName::Check))
                    .accessibility_label(address)
                    .on_click({
                        let location = location.clone();
                        move |_, _, cx| {
                            _ = choose.update(cx, |_, cx| {
                                cx.emit(SourcePickerEvent::Switch(location.clone()))
                            });
                        }
                    })
                    .child(
                        h_flex()
                            .w_full()
                            .gap_2()
                            .child(
                                Icon::new(icon(location, cx))
                                    .small()
                                    .flex_none()
                                    .text_color(theme.text_muted()),
                            )
                            .child(details)
                            .when(token, |row| {
                                let location = location.clone();
                                row.child(
                                    Button::new(("update-token", ix))
                                        .secondary_button()
                                        .label("Update token")
                                        .accessibility_label(format!(
                                            "Update token for {}",
                                            location.address()
                                        ))
                                        .on_click(move |_, window, cx| {
                                            cx.stop_propagation();
                                            _ = update.update(cx, |this, cx| {
                                                this.update_token(&location, window, cx)
                                            });
                                        }),
                                )
                            })
                            .when(!is_current, |row| {
                                let location = location.clone();
                                row.child(
                                    Button::new(("remove-source", ix))
                                        .inline_button()
                                        .icon(gpui_kit::assets::IconName::Trash)
                                        .tooltip(moves)
                                        .accessibility_label(format!("Remove {name}"))
                                        .on_click(move |_, _, cx| {
                                            cx.stop_propagation();
                                            _ = remove.update(cx, |_, cx| {
                                                cx.emit(SourcePickerEvent::Remove(location.clone()))
                                            });
                                        }),
                                )
                            }),
                    )
            })
            .collect::<Vec<_>>();
        let file_error = self.opening.as_ref().and_then(|o| o.error.clone());
        let actions = comp.connectors.iter().map(|connector| {
            let kind = connector.kind();
            let add = connector.add();
            let view = view.clone();
            v_flex()
                .child(
                    ListItem::new(add.id)
                        .child(
                            h_flex()
                                .gap_2()
                                .text_sm()
                                .child(Icon::new(add.menu_icon).small())
                                .child(add.menu),
                        )
                        .on_click(move |_, window, cx| {
                            _ = view.update(cx, |this, cx| this.start(kind, window, cx));
                        }),
                )
                .when(matches!(connector.form(), AddForm::File), |el| {
                    el.children(file_error.clone().map(|error| {
                        div()
                            .id("open-file-error")
                            .test_support()
                            .px_2()
                            .pb_1()
                            .text_xs()
                            .text_color(theme.danger())
                            .child(error)
                    }))
                })
        });
        v_flex()
            .w(px(380.))
            .gap_0p5()
            .child(
                h_flex()
                    .px_2()
                    .py_1()
                    .gap_2()
                    .text_sm()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(crate::art::icon::Mark(px(16.)))
                    .child("Sources"),
            )
            .child(
                v_flex()
                    .id("source-list")
                    .min_h_0()
                    .max_h(window.viewport_size().height - px(200.))
                    .child(v_flex().flex_none().children(rows))
                    .overflow_y_scrollbar(),
            )
            .child(div().my_1().h_px().bg(theme.border()))
            .children(actions)
            .into_any_element()
    }

    fn render_form(
        form: &Form,
        connector: &dyn Connector,
        view: WeakEntity<Self>,
        first: bool,
        cx: &App,
    ) -> AnyElement {
        let theme = tokens(cx);
        let id = connector.add().id;
        let checking = form.check_task.is_some();
        let field =
            |label: SharedString| div().text_sm().text_color(theme.text_muted()).child(label);
        let address_label: SharedString = match connector.form() {
            AddForm::Address { field, .. } | AddForm::Token { field, .. } => field.into(),
            AddForm::File => unreachable!(),
        };
        let address = form.address.read(cx).value();
        let incomplete = form.token.as_ref().is_some_and(|token| {
            address.trim().is_empty() || token.read(cx).value().trim().is_empty()
        });
        let only_choice = first && composition(cx).connectors.len() == 1;
        let dismiss = view.clone();
        let cancel = if first {
            Button::new("back-to-sources")
                .ghost()
                .label("Back")
                .icon(IconName::ArrowLeft)
        } else {
            Button::new("cancel-source").label("Cancel")
        }
        .disabled(checking)
        .on_click(move |_, _, cx| {
            _ = dismiss.update(cx, |this, cx| {
                this.reset();
                this.open = !first;
                cx.notify();
            });
        });
        let confirm = Button::new(SharedString::from(format!("{id}-confirm")))
            .primary()
            .when(only_choice, |button| button.w_full())
            .label(if form.updating {
                "Update token"
            } else if form.token.is_some() {
                "Connect"
            } else if form.error.is_some() {
                "Try again"
            } else {
                "Add server"
            })
            .tooltip(keys::label("enter"))
            .disabled(checking || incomplete)
            .loading(checking)
            .on_click(move |_, window, cx| {
                _ = view.update(cx, |this, cx| this.submit(window, cx));
            });

        v_flex()
            .id(SharedString::from(format!("{id}-form")))
            .test_support()
            .gap_3()
            .child(
                v_flex()
                    .gap_1()
                    .child(field(address_label.clone()))
                    .child(if form.updating {
                        div()
                            .id("token-stack")
                            .test_support()
                            .text_sm()
                            .truncate()
                            .tooltip(crate::app::layout::full_text(address.to_string()))
                            .child(address)
                            .into_any_element()
                    } else {
                        Input::new(&form.address)
                            .id(SharedString::from(format!("{id}-url")))
                            .aria_label(address_label)
                            .disabled(checking && form.token.is_some())
                            .into_any_element()
                    }),
            )
            .when_some(form.token.as_ref(), |el, token| {
                let label = match connector.form() {
                    AddForm::Token { account, .. } => capitalized(account.label()),
                    _ => unreachable!(),
                };
                el.child(
                    v_flex().gap_1().child(field(label.clone())).child(
                        Input::new(token)
                            .id(SharedString::from(format!("{id}-token")))
                            .aria_label(label)
                            .disabled(checking),
                    ),
                )
            })
            .when_some(form.error.clone(), |el, error| {
                el.child(
                    div()
                        .id(SharedString::from(format!("{id}-error")))
                        .test_support()
                        .text_sm()
                        .text_color(theme.danger())
                        .child(error),
                )
            })
            .child(
                h_flex()
                    .pt_1()
                    .gap_2()
                    .justify_end()
                    .when(first, |row| row.justify_between())
                    .when(!only_choice, |row| row.child(cancel))
                    .child(confirm),
            )
            .into_any_element()
    }
}

fn form_title(connector: &dyn Connector) -> &'static str {
    match connector.form() {
        AddForm::Address { title, .. } | AddForm::Token { title, .. } => title,
        AddForm::File => connector.add().first_run,
    }
}

fn capitalized(text: &str) -> SharedString {
    let mut chars = text.chars();
    match chars.next() {
        Some(first) => format!("{}{}", first.to_uppercase(), chars.as_str()).into(),
        None => SharedString::default(),
    }
}
