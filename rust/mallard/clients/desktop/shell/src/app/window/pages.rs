use super::*;

impl MallardWindow {
    pub(super) fn refresh_home(&mut self, cx: &mut Context<Self>) {
        let sources = self.source_picker.read(cx).sources.clone();
        self.home.update(cx, |home, cx| home.refresh(sources, cx));
        for feature in self.features() {
            feature.refresh(cx);
        }
    }

    pub fn show_page(&mut self, page: Page, window: &mut Window, cx: &mut Context<Self>) {
        if let Page::Feature(previous) = self.page
            && page != self.page
        {
            for feature in self.features() {
                feature.hide_page(previous, cx);
            }
        }
        self.page = page;
        self.ask
            .update(cx, |ask, cx| ask.set_wide(page == Page::Bill, cx));
        self.bill_page
            .update(cx, |bill, cx| bill.set_visible(page == Page::Bill, cx));
        match page {
            Page::Home => {
                self.refresh_home(cx);
                self.focus_home(window, cx);
            }
            Page::Explore => self.focus_active(window, cx),
            Page::Bill => self.open_bill_page(window, cx),
            Page::Feature(id) => {
                for feature in self.features() {
                    feature.show_page(id, window, cx);
                }
            }
        }
        cx.notify();
    }

    pub(super) fn focus_home(&self, window: &mut Window, cx: &mut App) {
        window.focus(&self.home.focus_handle(cx), cx);
    }

    fn open_bill_page(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.ask.update(cx, |ask, cx| ask.open(window, cx));
    }

    pub(super) fn render_bill_page(&self, _: &mut Context<Self>) -> AnyElement {
        self.bill_page.clone().into_any_element()
    }

    pub(super) fn on_bill_page_event(
        &mut self,
        _: &Entity<crate::bill_page::BillPage>,
        event: &crate::bill_page::BillPageEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let crate::bill_page::BillPageEvent::OpenStep(id) = event;
        self.show_page(Page::Explore, window, cx);
        self.open_step(*id, window, cx);
    }

    pub(super) fn page_for(&self, command: &Command) -> Option<Page> {
        match command {
            Command::OpenPalette
            | Command::ToggleAppearance
            | Command::FollowSystemAppearance
            | Command::ShowPage(_)
            | Command::Feature(_)
            | Command::ChooseAgent(_)
            | Command::SendAsk
            | Command::CancelAsk
            | Command::RetrySave
            | Command::DismissRestore
            | Command::DiscardSession => None,
            Command::OpenAsk | Command::ReplaceKey(_) | Command::RemoveKey(_)
                if self.page == Page::Bill =>
            {
                None
            }
            _ => Some(Page::Explore),
        }
    }
}
