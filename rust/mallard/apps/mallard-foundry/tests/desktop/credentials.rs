use super::*;
use gpui_kit::{App, ElementId, Focusable as _, Window};
use mallard_desktop_shell::workbench::tab::QueryTab;
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};

fn connection(url: &str) -> Account {
    Account::FoundryToken {
        stack: url.to_owned(),
    }
}

fn saved(url: &str) -> Saved {
    let stack = Location::new("foundry", url);
    Saved {
        tabs: vec![SavedTab {
            title: "Numbers".into(),
            sql: SQL.into(),
            source: Some(stack.clone()),
            path: None,
        }],
        sources: vec![stack.clone()],
        source: Some(stack),
        accounts: vec![connection(url)],
        ..Saved::default()
    }
}

struct Desktop {
    window: WindowHandle<Root>,
    view: Entity<MallardWindow>,
    dir: tempfile::TempDir,
}

impl Desktop {
    fn restore(saved: Saved, cx: &mut TestAppContext) -> Self {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::at(dir.path().join("state.json"));
        store.save(1, &saved).unwrap();
        let (window, view) = open(mallard_foundry::composition(), store, cx);
        cx.simulate_window_resize(window.into(), app::MIN_WINDOW_SIZE);
        cx.run_until_parked();
        Self { window, view, dir }
    }

    fn frame<T>(&self, cx: &mut TestAppContext, f: impl FnOnce(&mut Window, &mut App) -> T) -> T {
        let result = cx
            .update_window(self.window.into(), |_, w, cx| {
                w.render_frame(cx);
                f(w, cx)
            })
            .unwrap();
        cx.run_until_parked();
        result
    }

    fn click(&self, id: impl Into<ElementId>, cx: &mut TestAppContext) {
        self.frame(cx, |w, cx| w.click(id, cx));
    }

    fn enter(&self, text: &str, cx: &mut TestAppContext) {
        self.frame(cx, |w, cx| {
            w.input(text, cx);
            w.press("enter", cx);
        });
    }

    fn command(&self, name: &str, cx: &mut TestAppContext) {
        self.frame(cx, |w, cx| w.press(keys::PALETTE, cx));
        self.enter(name, cx);
    }

    fn wait_for(&self, id: &'static str, visible: bool, cx: &mut TestAppContext) {
        wait(cx, 5, |cx| {
            self.frame(cx, |w, _| w.try_find(id).is_some() == visible)
        });
    }

    fn wait_for_answers(&self, expected: usize, cx: &mut TestAppContext) {
        wait(cx, 5, |_| {
            Journal::open(Some(self.dir.path().join("journal.json")))
                .journeys()
                .filter(|j| j.answer.is_some())
                .count()
                == expected
        });
    }

    fn check_form(&self, address: &str, cx: &mut TestAppContext) {
        cx.update(|cx| {
            let picker = self.view.read(cx).source_picker.read(cx);
            let form = picker.form.as_ref().unwrap();
            assert_eq!(form.address.read(cx).value().as_ref(), address);
            assert!(form.token.as_ref().unwrap().read(cx).value().is_empty());
        });
    }

    fn active(&self, cx: &mut TestAppContext) -> Entity<QueryTab> {
        cx.update(|cx| self.view.read(cx).active_tab().clone())
    }
}

fn run_sql(tab: &Entity<QueryTab>, cx: &mut TestAppContext) {
    cx.update(|cx| {
        tab.update(cx, |tab, cx| {
            assert_eq!(tab.sql(cx), SQL);
            tab.run(cx);
        })
    });
    wait(cx, 5, |cx| cx.update(|cx| !tab.read(cx).is_running()));
}

#[gpui_kit::test]
fn a_parameterized_history_entry_does_not_block_the_next_foundry_query(cx: &mut TestAppContext) {
    use mallard_desktop_shell::app::saved::{Ran, RanOutcome};
    keychain::use_memory_for_tests();
    let (url, seen) = stack::serve(respond);
    connection(&url).store(stack::TOKEN).unwrap();
    let mut session = saved(&url);
    session.history.push(Ran {
        sql: "SELECT $1".into(),
        params: vec![json!(123)],
        at: 0,
        took_ms: 1,
        outcome: RanOutcome::Rows {
            rows: 1,
            truncated: false,
        },
    });
    let desktop = Desktop::restore(session, cx);
    desktop.click("nav-explore", cx);
    desktop.frame(cx, |w, cx| w.press(keys::LAST_RUN, cx));
    let tab = desktop.active(cx);
    wait(cx, 5, |cx| cx.update(|cx| !tab.read(cx).is_running()));
    assert!(!seen.lock().unwrap().iter().any(|r| r.contains("SELECT $1")));
    desktop.frame(cx, |w, cx| {
        assert_eq!(tab.read(cx).sql(cx), "SELECT $1");
        let editor = tab.read(cx).editor.clone();
        editor.update(cx, |editor, cx| editor.set_value(SQL.to_owned(), w, cx));
    });
    run_sql(&tab, cx);
    cx.update(|cx| assert_eq!(tab.read(cx).table.read(cx).dump(cx).1.len(), 4));
}

#[gpui_kit::test]
fn bill_uses_the_current_stack_even_when_another_was_saved_last(cx: &mut TestAppContext) {
    keychain::use_memory_for_tests();
    let (url, first) = stack::serve(respond);
    let (other, second) = stack::serve_with_token(|request, token| {
        if token == "replacement" {
            respond(request)
        } else {
            stack::json(401, "{}")
        }
    });
    connection(&url).store(stack::TOKEN).unwrap();
    connection(&other).store(stack::TOKEN).unwrap();
    let mut session = saved(&url);
    session.sources.push(Location::new("foundry", &other));
    session.accounts = vec![connection(&other)];
    let desktop = Desktop::restore(session, cx);

    desktop.click("nav-explore", cx);
    desktop.click("source", cx);
    desktop.click("connect-foundry", cx);
    desktop.check_form("", cx);
    desktop.click("cancel-source", cx);
    desktop.click(("update-token", 1usize), cx);
    desktop.check_form(&other, cx);
    desktop.enter("replacement", cx);
    desktop.wait_for("connect-foundry-form", false, cx);
    assert_eq!(
        connection(&other).secret().unwrap().unwrap().expose(),
        "replacement"
    );
    assert_eq!(
        connection(&url).secret().unwrap().unwrap().expose(),
        stack::TOKEN
    );
    cx.update(|cx| assert_eq!(desktop.view.read(cx).shown().address(), url));
    desktop.click("nav-bill", cx);
    desktop.enter("Check this stack.", cx);
    desktop.wait_for_answers(1, cx);
    let asked = |requests: &stack::Seen| {
        requests
            .lock()
            .unwrap()
            .iter()
            .any(|r| r.starts_with("POST /api/v2/llm/proxy/"))
    };
    assert!(!asked(&second), "Bill sent the question to the wrong stack");
    assert!(asked(&first));
}

#[gpui_kit::test]
fn updating_a_token_keeps_the_stack_and_reconnects_open_tabs_and_bill(cx: &mut TestAppContext) {
    keychain::use_memory_for_tests();
    let expired = Arc::new(AtomicBool::new(false));
    let rotated = expired.clone();
    let (url, _) = stack::serve_with_token(move |request, token| {
        let expected = if rotated.load(Ordering::Relaxed) {
            "new-token"
        } else {
            stack::TOKEN
        };
        if token == expected {
            respond(request)
        } else {
            stack::json(401, "{}")
        }
    });
    let account = connection(&url);
    account.store(stack::TOKEN).unwrap();
    let mut session = saved(&url);
    session.tabs.push(session.tabs[0].clone());
    let desktop = Desktop::restore(session, cx);
    desktop.click("nav-explore", cx);
    desktop.click("open-ask", cx);
    desktop.enter("Check the numbers.", cx);
    desktop.wait_for_answers(1, cx);
    let active = desktop.active(cx);
    run_sql(&active, cx);
    expired.store(true, Ordering::Relaxed);

    run_sql(&active, cx);
    desktop.frame(cx, |w, _| {
        assert_eq!(
            w.within("query-error").find("recover").label(),
            Some("Update token")
        )
    });
    desktop.click("recover", cx);
    desktop.check_form(&url, cx);
    desktop.frame(cx, |w, cx| {
        let token = w.find("connect-foundry-token").bounds();
        let cancel = w.find("cancel-source").bounds();
        let submit = w.find("connect-foundry-confirm").bounds();
        assert_eq!(cancel.top(), submit.top());
        assert!(cancel.right() < submit.left());
        assert!(token.bottom() < submit.top());
        w.input("discard-this", cx);
    });
    desktop.click("cancel-source", cx);
    assert_eq!(account.secret().unwrap().unwrap().expose(), stack::TOKEN);
    desktop.click(("update-token", 0usize), cx);
    desktop.enter("invalid-token", cx);
    desktop.wait_for("connect-foundry-error", true, cx);
    assert_eq!(account.secret().unwrap().unwrap().expose(), stack::TOKEN);
    desktop.frame(cx, |w, cx| w.press("secondary-a", cx));
    desktop.enter("new-token", cx);
    desktop.wait_for("connect-foundry-form", false, cx);
    assert_eq!(account.secret().unwrap().unwrap().expose(), "new-token");
    desktop.frame(cx, |w, cx| {
        assert!(w.try_find("query-error").is_none());
        assert!(active.read(cx).editor.focus_handle(cx).is_focused(w));
        assert_eq!(
            active.read(cx).status_line(cx).0,
            "Showing the previous result"
        );
    });
    let tabs = cx.update(|cx| desktop.view.read(cx).tabs.clone());
    assert_eq!(tabs.len(), 2);
    for tab in &tabs {
        run_sql(tab, cx);
        cx.update(|cx| assert_eq!(tab.read(cx).table.read(cx).dump(cx).1.len(), 4));
    }
    desktop.click("nav-bill", cx);
    desktop.enter("Check after renewal.", cx);
    desktop.wait_for_answers(2, cx);
    assert!(gpui_kit::VisualTestContext::from_window(desktop.window.into(), cx).simulate_close());
    for name in ["state.json", "journal.json"] {
        let contents = std::fs::read_to_string(desktop.dir.path().join(name)).unwrap();
        for token in [stack::TOKEN, "discard-this", "invalid-token", "new-token"] {
            assert!(!contents.contains(token));
        }
    }
    let store = Store::at(desktop.dir.path().join("state.json"));
    let (_, reopened) = open(mallard_foundry::composition(), store, cx);
    cx.run_until_parked();
    cx.update(|cx| {
        let app = reopened.read(cx);
        assert_eq!(app.shown().address(), url);
        assert_eq!(app.saved(cx).sources, [Location::new("foundry", url)]);
    });
}

#[gpui_kit::test]
fn updating_and_removing_bills_token_also_changes_sql(cx: &mut TestAppContext) {
    keychain::use_memory_for_tests();
    let (resume, paused) = std::sync::mpsc::channel();
    let delay = Arc::new(AtomicBool::new(false));
    let delay_query = delay.clone();
    let (url, requests) = stack::serve_with_token(move |request, token| {
        if request.starts_with("POST /api/v2/sqlQueries/execute")
            && delay_query.swap(false, Ordering::Relaxed)
        {
            let _ = paused.recv_timeout(Duration::from_secs(5));
        }
        if token == "valid" {
            respond(request)
        } else {
            stack::json(401, "{}")
        }
    });
    let account = connection(&url);
    account.store("expired").unwrap();
    let desktop = Desktop::restore(saved(&url), cx);
    wait(cx, 5, |cx| {
        desktop.frame(cx, |w, _| {
            !w.find(("home-tile", 0usize))
                .label()
                .unwrap()
                .contains("Checking")
        })
    });
    desktop.frame(cx, |w, _| {
        assert_eq!(
            w.find(("home-tile", 0usize)).label(),
            Some("Explore, Check your Foundry token")
        );
    });
    desktop.command("Update Foundry token", cx);
    desktop.frame(cx, |w, cx| {
        assert_eq!(desktop.view.read(cx).page(), Page::Explore);
        assert!(w.find("connect-foundry-form").visible());
        w.press("escape", cx);
    });
    desktop.click("nav-bill", cx);
    desktop.enter("Use the current stack.", cx);
    desktop.wait_for("replace-rejected-key", true, cx);
    desktop.click("replace-rejected-key", cx);
    desktop.click("cancel-api-key", cx);
    assert_eq!(account.secret().unwrap().unwrap().expose(), "expired");
    desktop.click("bill-model", cx);
    desktop.frame(cx, |w, cx| {
        assert!(w.find("popup-menu").bounds().bottom() < w.find("bill-model").bounds().top());
        let mut menu = w.within("popup-menu");
        let item = (0usize..)
            .map_while(|i| menu.try_find(i))
            .position(|row| row.label() == Some("Update Foundry token…"))
            .unwrap();
        menu.click(item, cx);
    });
    desktop.enter("bad", cx);
    desktop.wait_for("ask-notice", true, cx);
    assert_eq!(account.secret().unwrap().unwrap().expose(), "expired");
    desktop.frame(cx, |w, cx| w.press("secondary-a", cx));
    desktop.enter("valid", cx);
    desktop.wait_for("api-key-form", false, cx);
    assert_eq!(account.secret().unwrap().unwrap().expose(), "valid");
    desktop.click("nav-explore", cx);
    desktop.frame(cx, |w, _| assert!(w.try_find("ask-panel").is_none()));
    let tab = desktop.active(cx);
    run_sql(&tab, cx);
    cx.update(|cx| assert_eq!(tab.read(cx).table.read(cx).dump(cx).1.len(), 4));

    delay.store(true, Ordering::Relaxed);
    cx.update(|cx| tab.update(cx, QueryTab::run));
    wait(cx, 5, |_| !delay.load(Ordering::Relaxed));
    desktop.command("Remove Foundry token", cx);
    desktop.wait_for("ask-notice", true, cx);
    assert!(account.secret().unwrap().is_none());
    cx.update(|cx| assert!(!tab.read(cx).is_running()));
    resume.send(()).unwrap();
    let sent = requests.lock().unwrap().len();
    run_sql(&tab, cx);
    assert_eq!(
        requests.lock().unwrap().len(),
        sent,
        "SQL reused a removed token"
    );
    desktop.frame(cx, |w, cx| {
        assert!(desktop.view.read(cx).source(cx).is_none());
        assert_eq!(
            w.within("query-error").find("recover").label(),
            Some("Update token")
        );
        assert!(w.try_find("retry-catalog").is_none());
    });
}

#[gpui_kit::test]
fn reconnecting_a_removed_source_reuses_bills_login(cx: &mut TestAppContext) {
    keychain::use_memory_for_tests();
    let (url, _) = stack::serve(respond);
    let account = connection(&url);
    account.store(stack::TOKEN).unwrap();
    let desktop = Desktop::restore(
        Saved {
            accounts: vec![account],
            ..Saved::default()
        },
        cx,
    );
    wait(cx, 5, |cx| {
        cx.update(|cx| desktop.view.read(cx).has_source(cx))
    });
    desktop.frame(cx, |w, cx| {
        assert_eq!(desktop.view.read(cx).shown().address(), url);
        assert!(w.try_find("connect-foundry-form").is_none());
    });
}

#[gpui_kit::test]
fn reconnecting_without_a_saved_token_keeps_the_url_and_returns_to_sql(cx: &mut TestAppContext) {
    keychain::use_memory_for_tests();
    let (url, _) = stack::serve(respond);
    let mut session = saved(&url);
    session.accounts.clear();
    let desktop = Desktop::restore(session, cx);
    desktop.check_form(&url, cx);
    desktop.enter(stack::TOKEN, cx);
    desktop.wait_for("connect-foundry-form", false, cx);
    desktop.frame(cx, |w, cx| {
        let app = desktop.view.read(cx);
        assert_eq!(app.page(), Page::Explore);
        assert!(w.try_find("session-error").is_none());
        assert_eq!(app.active_tab().read(cx).sql(cx), SQL);
        assert_eq!(app.saved(cx).sources, [Location::new("foundry", url)]);
    });
}
