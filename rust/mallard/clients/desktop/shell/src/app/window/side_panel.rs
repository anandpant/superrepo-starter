use super::{item_menu::Target, *};
use crate::{ask::AskPanelEvent, notebook::NotebookEvent};
use uuid::Uuid;

impl MallardWindow {
    pub(super) fn open_ask(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.ask.update(cx, |ask, cx| ask.open(window, cx));
        self.ask_panel = Some(AskView::Ask);
        cx.notify();
    }

    pub(super) fn show_journeys(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.ask_panel = Some(AskView::Journeys);
        self.focus_journeys(window, cx);
        cx.notify();
    }

    pub(super) fn close_ask_panel(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.ask_panel = None;
        if self.ask.update(cx, |ask, cx| ask.close(cx)) {
            self.unfollow(cx);
        }
        self.focus_active(window, cx);
        cx.notify();
    }

    pub(super) fn unfollow(&mut self, cx: &mut Context<Self>) {
        self.notebook.update(cx, |notebook, cx| {
            notebook.select(None, cx);
            cx.notify();
        });
    }

    fn render_ask_header(&self, view: AskView, cx: &Context<Self>) -> impl IntoElement + use<> {
        let theme = tokens(cx);
        let bill = self.panel_bill.clone();
        h_flex()
            .id("ask-header")
            .test_support()
            .on_hover(move |hovered, _, cx| bill.update(cx, |bill, cx| bill.hover(*hovered, cx)))
            .px_2()
            .py_1p5()
            .gap_2()
            .border_b_1()
            .border_color(theme.border())
            .child(self.panel_bill.clone())
            .child(
                TabBar::new("ask-views")
                    .view_tabs(cx)
                    .selected_index(match view {
                        AskView::Ask => 0,
                        AskView::Journeys => 1,
                    })
                    .on_click(|ix, window, cx| {
                        let cmd = if *ix == 0 {
                            Command::OpenAsk
                        } else {
                            Command::ShowJourneys
                        };
                        window.dispatch_action(Box::new(cmd), cx);
                    })
                    .child(Tab::new().label(ASK_BILL))
                    .child(Tab::new().label(NOTEBOOK)),
            )
            .child(div().flex_1())
            .child(
                Button::new("open-bill-page")
                    .inline_button()
                    .icon(IconName::Maximize)
                    .accessibility_label("Open Bill’s page")
                    .tooltip("Open Bill’s page")
                    .on_click(Command::ShowPage(Page::Bill).on_click()),
            )
            .child(
                Button::new("close-ask")
                    .inline_button()
                    .icon(IconName::Close)
                    .accessibility_label(Command::CloseAsk.definition().palette)
                    .tooltip(Command::CloseAsk.hint())
                    .on_click(Command::CloseAsk.on_click()),
            )
    }

    pub(super) fn render_ask_panel(&self, view: AskView, cx: &Context<Self>) -> AnyElement {
        let theme = tokens(cx);
        let body = match view {
            AskView::Ask => self.ask.clone().into_any_element(),
            AskView::Journeys => self.notebook.clone().into_any_element(),
        };
        v_flex()
            .id("ask-panel")
            .test_support()
            .key_context("AskPanel")
            .size_full()
            .border_l_1()
            .border_color(theme.border())
            .child(self.render_ask_header(view, cx))
            .child(div().flex_1().min_h_0().child(body))
            .into_any_element()
    }

    pub(super) fn open_journey(&mut self, id: Uuid, window: &mut Window, cx: &mut Context<Self>) {
        if self
            .notebook
            .update(cx, |notebook, cx| notebook.open_journey(id, window, cx))
        {
            self.ask_panel = Some(AskView::Journeys);
            cx.notify();
        }
    }

    fn show_step(
        &mut self,
        journey: Uuid,
        step: Uuid,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.open_journey(journey, window, cx);
        self.notebook
            .update(cx, |notebook, _| notebook.focus_on_step(step));
    }

    pub(super) fn focus_journeys(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let focus = self.notebook.read(cx).keys.focus.clone();
        focus.focus(window, cx);
    }

    pub(super) fn close_journey(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.notebook
            .update(cx, |notebook, cx| notebook.close_journey(window, cx));
        cx.notify();
    }

    pub(super) fn open_step(&mut self, id: Uuid, window: &mut Window, cx: &mut Context<Self>) {
        let Some(step) = self.notebook.read(cx).step(id) else {
            return;
        };
        let (sql, params) = (step.started.sql.clone(), step.started.params.clone());
        let notebook = self.notebook.read(cx);
        let (location, replay) = match notebook.local_source(step.started.journey_id).cloned() {
            Some(location) => (location, None),
            None => {
                let Some(location) = notebook.remote_location().cloned() else {
                    return;
                };
                let catalog = self.known_catalog(&location);
                let replay = self
                    .features
                    .iter()
                    .find_map(|f| f.replay(&location, step.outcome.snapshot_id, catalog.clone()));
                (location, replay)
            }
        };
        self.new_tab_on(location, &sql, window, cx);
        self.active_tab()
            .clone()
            .update(cx, |tab, cx| tab.rerun(&params, replay, window, cx));
    }

    pub(super) fn on_notebook_event(
        &mut self,
        notebook: &Entity<Notebook>,
        event: &NotebookEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match event {
            NotebookEvent::Saved(problem) => {
                if matches!(self.session_error, None | Some((_, SessionIssue::Notebook))) {
                    self.session_error = problem.as_ref().map(|cause| {
                        (format!("Couldn’t save the local notebook. {cause} Check your data folder’s permissions and available space.").into(), SessionIssue::Notebook)
                    });
                    cx.notify();
                }
            }
            NotebookEvent::Steps(change) => self.ask.update(cx, |ask, cx| ask.record(change, cx)),
            NotebookEvent::Unlisted(id) => {
                if !self.ask.read(cx).is_open() {
                    notebook.update(cx, |notebook, cx| {
                        if notebook.selected() == Some(*id) && notebook.journey(*id).is_none() {
                            notebook.select(None, cx);
                            cx.notify();
                        }
                    });
                }
            }
            NotebookEvent::OpenStep(id) => self.open_step(*id, window, cx),
            NotebookEvent::JourneyMenu { ix, at } => {
                self.open_sidebar_menu(Some((Some(Entries::Journeys), *ix)), *at, window, cx)
            }
            NotebookEvent::StepMenu { step, focus, at } => {
                self.show_menu(Target::Step(*step), focus.clone(), *at, window, cx)
            }
        }
    }

    pub fn open_preview(
        &mut self,
        title: SharedString,
        location: Location,
        sql: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.show_page(Page::Explore, window, cx);
        let tab = self.add_tab(title, sql, location, window, cx);
        self.select_tab(self.tabs.len() - 1, window, cx);
        tab.update(cx, crate::workbench::tab::QueryTab::preview);
    }

    pub(super) fn on_ask_event(
        &mut self,
        _: &Entity<AskPanel>,
        event: &AskPanelEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match event {
            AskPanelEvent::Changed => self.save_soon(cx),
            AskPanelEvent::Credentials(location, source) => {
                if self.source_picker.read(cx).sources.contains(location) {
                    self.refresh_connection(location, source.as_ref(), window, cx);
                }
            }
            AskPanelEvent::Reveal { focus_question } => {
                if self.ask_panel != Some(AskView::Ask) {
                    self.ask_panel = Some(AskView::Ask);
                    if *focus_question {
                        self.ask
                            .update(cx, |ask, cx| ask.focus_question(window, cx));
                    }
                    cx.notify();
                }
            }
            AskPanelEvent::Journey(journey) => {
                self.notebook
                    .update(cx, |notebook, cx| notebook.follow(journey.clone(), cx));
                self.bill_page.update(cx, |page, cx| page.follow_live(cx));
            }
            AskPanelEvent::Unfollow => self.unfollow(cx),
            AskPanelEvent::Detail(detail) => self
                .notebook
                .update(cx, |notebook, cx| notebook.detail(detail.clone(), cx)),
            AskPanelEvent::ShowStep { journey, step } if self.page == Page::Bill => self
                .bill_page
                .update(cx, |page, cx| page.show_step(*journey, *step, cx)),
            AskPanelEvent::ShowStep { journey, step } => {
                self.show_step(*journey, *step, window, cx)
            }
            AskPanelEvent::Recorded(source, event) => self
                .notebook
                .update(cx, |notebook, cx| notebook.record_local(source, event, cx)),
        }
    }
}
