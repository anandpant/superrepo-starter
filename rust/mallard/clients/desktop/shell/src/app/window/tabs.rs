use super::*;

const CLOSED_TABS: usize = 20;

impl MallardWindow {
    pub fn active_tab(&self) -> &Entity<QueryTab> {
        &self.tabs[self.active]
    }

    pub(super) fn focus_active(&self, window: &mut Window, cx: &mut App) {
        if let Some(tab) = self.tabs.get(self.active) {
            tab.read(cx)
                .editor
                .clone()
                .update(cx, |editor, cx| editor.focus(window, cx));
        }
    }

    pub(super) fn add_tab(
        &mut self,
        title: SharedString,
        sql: &str,
        location: Location,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Entity<QueryTab> {
        let checker = self.checker_for(&location);
        let source = self.source_for(&location, cx).ok();
        let tab = cx.new(|cx| QueryTab::new(title, sql, location, source, checker, window, cx));
        self.tab_subscriptions.insert(
            tab.entity_id(),
            [
                cx.subscribe(&tab, Self::on_tab_event),
                cx.observe(&tab, |_, _, cx| cx.notify()),
            ],
        );
        self.tabs.push(tab.clone());
        tab
    }

    pub(super) fn restore_tab(
        &mut self,
        saved: SavedTab,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Entity<QueryTab> {
        let location = saved.source.unwrap_or_else(|| self.shown.clone());
        let tab = self.add_tab(saved.title.into(), &saved.sql, location, window, cx);
        if let Some(path) = saved.path {
            let contents = std::fs::read_to_string(&path).ok().map(Into::into);
            tab.update(cx, |tab, cx| tab.attach_file(path, contents, cx));
        }
        tab
    }

    fn remember_closed(&mut self, ix: usize, tab: &Entity<QueryTab>, cx: &App) {
        let saved = saved_tab(tab.read(cx), cx);
        if saved.path.is_none() && saved.sql.trim().is_empty() {
            return;
        }
        self.closed.push((ix, saved));
        if self.closed.len() > CLOSED_TABS {
            self.closed.remove(0);
        }
    }

    pub fn reopen_closed_tab(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some((ix, saved)) = self.closed.pop() else {
            return;
        };
        let tab = self.restore_tab(saved, window, cx);
        self.tabs.pop();
        let ix = ix.min(self.tabs.len());
        self.tabs.insert(ix, tab);
        self.select_tab(ix, window, cx);
    }

    pub fn can_reopen_closed_tab(&self) -> bool {
        !self.closed.is_empty()
    }

    pub fn new_tab(&mut self, sql: &str, window: &mut Window, cx: &mut Context<Self>) {
        let location = self.location(cx);
        self.new_tab_on(location, sql, window, cx);
    }

    pub(super) fn new_tab_on(
        &mut self,
        location: Location,
        sql: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let title = next_title(self.tabs.iter().map(|t| t.read(cx).title.as_ref()));
        self.add_tab(title, sql, location, window, cx);
        self.select_tab(self.tabs.len() - 1, window, cx);
    }

    pub(super) fn new_named_tab(
        &mut self,
        title: SharedString,
        sql: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Entity<QueryTab> {
        let location = self.location(cx);
        let tab = self.add_tab(title, sql, location, window, cx);
        self.select_tab(self.tabs.len() - 1, window, cx);
        tab
    }

    pub fn select_tab(&mut self, ix: usize, window: &mut Window, cx: &mut Context<Self>) {
        self.renaming = None;
        self.close_history();
        self.active = ix.min(self.tabs.len() - 1);
        self.tab_scroll.scroll_to_item(self.active);
        self.focus_active(window, cx);
        self.show_source(false, window, cx);
        self.save_soon(cx);
        cx.notify();
    }

    pub(super) fn close_other_tabs(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let active = self.active_tab().clone();
        for (ix, tab) in self.tabs.clone().into_iter().enumerate().rev() {
            if tab != active {
                self.remember_closed(ix, &tab, cx);
            }
        }
        self.tabs.retain(|tab| tab == &active);
        self.tab_subscriptions
            .retain(|id, _| *id == active.entity_id());
        self.select_tab(0, window, cx);
    }

    pub fn close_tab(&mut self, ix: usize, window: &mut Window, cx: &mut Context<Self>) {
        if ix >= self.tabs.len() {
            return;
        }
        let tab = self.tabs.remove(ix);
        self.remember_closed(ix, &tab, cx);
        self.tab_subscriptions.remove(&tab.entity_id());
        if self.tabs.is_empty() {
            let location = tab.read(cx).location().clone();
            self.add_tab("Query 1".into(), "", location, window, cx);
        }
        if self.active > ix || self.active >= self.tabs.len() {
            self.active = self.active.saturating_sub(1);
        }
        self.select_tab(self.active, window, cx);
    }

    fn on_tab_event(&mut self, tab: Entity<QueryTab>, event: &TabEvent, cx: &mut Context<Self>) {
        if let TabEvent::Ran(ran) = event {
            let location = tab.read(cx).location().clone();
            for feature in self.features() {
                feature.ran(&location, cx);
            }
            if self.history_open && !self.history.is_empty() {
                let history = &mut self.menus.history;
                history.cursor = (history.cursor + 1).min(HISTORY - 1);
            }
            self.history.insert(0, ran.clone());
            self.history.truncate(HISTORY);
            cx.notify();
        }
        self.save_soon(cx);
    }
}

fn next_title<'a>(titles: impl Iterator<Item = &'a str>) -> SharedString {
    let n = titles
        .filter_map(|t| t.strip_prefix("Query ")?.parse::<usize>().ok())
        .max()
        .unwrap_or(0);
    format!("Query {}", n + 1).into()
}

#[cfg(test)]
mod tests {
    use super::next_title;

    #[test]
    fn new_tabs_number_past_the_highest_title() {
        assert_eq!(
            next_title(["Query 1", "Query 4", "costs"].into_iter()),
            "Query 5"
        );
        assert_eq!(next_title(std::iter::empty()), "Query 1");
    }
}
