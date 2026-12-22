use std::{path::PathBuf, rc::Rc};

use gpui_kit::{
    TestSupportExt as _,
    component::{
        Icon, IconName, Sizable as _,
        button::Button,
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
use mallard_agent_loop::Secret;
use mallard_source::Location;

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
    Account(Location, Account),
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
        let Some(address) = account
            .as_ref()
            .and_then(Account::address)
            .map(str::to_owned)
        else {
            self.show_form(kind, None, None, window, cx);
            return;
        };
        let location = Location::new(kind, address.clone());
        if self.sources.contains(&location) {
            cx.emit(SourcePickerEvent::Switch(location));
            return;
        }
        let opened = account
            .as_ref()
            .map(Account::secret)
            .transpose()
            .map(Option::flatten)
            .and_then(|secret| match secret {
                Some(secret) => connector.open(&address, Some(&secret)).map(Some),
                None => Ok(None),
            });
        let check = cx.background_spawn(crate::runtime::enter(async move {
            match opened? {
                Some(source) => source.check().await.map(|()| true),
                None => Ok(false),
            }
        }));
        self.show_form(kind, Some(address.clone()), None, window, cx);
        if let Some(form) = &mut self.form {
            form.check_task = Some(cx.spawn_in(window, async move |this, cx| {
                let result: anyhow::Result<bool> = check.await;
                _ = this.update_in(cx, |this, window, cx| match result {
                    Ok(true) => {
                        this.form = None;
                        cx.emit(SourcePickerEvent::Switch(location));
                    }
                    Ok(false) => this.show_form(kind, Some(address), None, window, cx),
                    Err(e) => this.show_form(
                        kind,
                        Some(address),
                        Some(format!("{e:#}").into()),
                        window,
                        cx,
                    ),
                });
            }));
        }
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

    pub(crate) fn show_form(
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
        let mut enter = vec![];
        match &token {
            Some(token) => {
                let next = token.clone();
                enter.push(
                    cx.subscribe_in(&typed, window, move |_, _, event, window, cx| {
                        if let InputEvent::PressEnter { .. } = event {
                            next.update(cx, |input, cx| input.focus(window, cx));
                        }
                    }),
                );
                enter.push(
                    cx.subscribe_in(token, window, |this, _, event, window, cx| {
                        if let InputEvent::PressEnter { .. } = event {
                            this.submit(window, cx);
                        }
                    }),
                );
            }
            None => enter.push(
                cx.subscribe_in(&typed, window, |this, _, event, window, cx| match event {
                    InputEvent::PressEnter { .. } => this.submit(window, cx),
                    InputEvent::Change => {
                        if let Some(form) = this.form.as_mut()
                            && form.address.read(cx).value().as_ref() != form.submitted
                        {
                            form.error = None;
                            form.check_task = None;
                            cx.notify();
                        }
                    }
                    _ => {}
                }),
            ),
        }
        self.form = Some(Form {
            kind,
            address: typed,
            token,
            error,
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
        let secret = token.clone().map(Secret::new);
        let opened = connector.open(&address, secret.as_ref());
        let check = cx.background_spawn(crate::runtime::enter(async move {
            opened?.check().await?;
            if let (Some(account), Some(token)) = (&account, &token) {
                account.store(token)?;
            }
            anyhow::Ok(account.filter(|_| token.is_some()))
        }));
        form.check_task = Some(cx.spawn_in(window, async move |this, cx| {
            let result = check.await;
            _ = this.update(cx, |this, cx| match result {
                Ok(account) => {
                    if account.is_some() {
                        this.form = None;
                    }
                    if let Some(account) = account {
                        cx.emit(SourcePickerEvent::Account(location.clone(), account));
                    }
                    cx.emit(SourcePickerEvent::Switch(location));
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
        let back = Button::new("back-to-sources")
            .inline_button()
            .label("Back")
            .icon(IconName::ArrowLeft)
            .on_click(cx.listener(|this, _, _, cx| this.close(cx)));
        let content = if let Some(form) = &self.form
            && let Some(connector) = comp.connector(form.kind)
        {
            body.child(heading(form_title(connector.as_ref()).into()))
                .child(Self::render_form(form, connector.as_ref(), view, cx))
                .child(back)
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
        let current_name = comp.name(&self.current);
        let rows = self
            .sources
            .iter()
            .enumerate()
            .map(|(ix, location)| {
                let is_current = *location == self.current;
                let (name, address) = (comp.name(location), location.address().to_owned());
                let (choose, remove) = (view.clone(), view.clone());
                let moves = format!("Remove. Tabs on it move to {current_name}.");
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
            match &self.form {
                Some(form) if form.kind == kind => {
                    Self::render_form(form, connector.as_ref(), view.clone(), cx)
                }
                _ => {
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
                        .into_any_element()
                }
            }
        });
        v_flex()
            .w(px(340.))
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
        cx: &App,
    ) -> AnyElement {
        let theme = tokens(cx);
        let id = connector.add().id;
        let field = |text: SharedString| div().text_xs().text_color(theme.text_muted()).child(text);
        let checking = form.check_task.is_some();
        let confirm = Button::new(SharedString::from(format!("{id}-confirm")))
            .primary_button()
            .label(match (&form.token, &form.error) {
                (Some(_), _) => "Connect",
                (None, Some(_)) => "Try again",
                (None, None) => "Add",
            })
            .tooltip(keys::label("enter"))
            .loading(checking)
            .on_click(move |_, window, cx| {
                _ = view.update(cx, |this, cx| this.submit(window, cx));
            });
        let error = form.error.clone().map(|error| {
            div()
                .id(SharedString::from(format!("{id}-error")))
                .test_support()
                .text_xs()
                .text_color(theme.danger())
                .child(error)
        });
        let address_label: SharedString = match connector.form() {
            AddForm::Address { field, .. } | AddForm::Token { field, .. } => field.into(),
            AddForm::File => "".into(),
        };
        match &form.token {
            None => v_flex()
                .id(SharedString::from(format!("{id}-form")))
                .test_support()
                .p_1()
                .gap_1p5()
                .child(
                    h_flex()
                        .gap_1()
                        .child(
                            Input::new(&form.address)
                                .aria_label(address_label)
                                .small()
                                .flex_1(),
                        )
                        .child(confirm),
                )
                .children(error)
                .into_any_element(),
            Some(token) => {
                let token_label: SharedString = match connector.form() {
                    AddForm::Token { account, .. } => account.label().into(),
                    _ => "Token".into(),
                };
                v_flex()
                    .id(SharedString::from(format!("{id}-form")))
                    .test_support()
                    .p_1()
                    .gap_1()
                    .child(field(address_label.clone()))
                    .child(
                        Input::new(&form.address)
                            .id(SharedString::from(format!("{id}-url")))
                            .aria_label(address_label)
                            .small(),
                    )
                    .child(field(capitalized(&token_label)))
                    .child(
                        h_flex()
                            .gap_1()
                            .child(
                                Input::new(token)
                                    .id(SharedString::from(format!("{id}-token")))
                                    .aria_label(capitalized(&token_label))
                                    .small()
                                    .flex_1(),
                            )
                            .child(confirm),
                    )
                    .children(error)
                    .into_any_element()
            }
        }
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
