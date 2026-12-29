#[path = "../../../agent/bill/test-support/foundry.rs"]
mod fixture;

#[path = "desktop/proxy.rs"]
mod proxy;

#[path = "desktop/credentials.rs"]
mod credentials;

use std::time::{Duration, Instant};

use gpui_kit::{
    AppContext as _, Bounds, Entity, TestAppContext, WindowBounds, WindowHandle, base::Root,
    component::table::TableDelegate as _, px, size, test::TestWindowExt as _,
};
use mallard_desktop_shell::{
    app::{
        self, CatalogState, MallardWindow, Page, keys,
        saved::{Saved, SavedTab, Store},
    },
    composition::Composition,
    notebook::journal::Journal,
    sources::{
        accounts::{Account, Kind},
        keychain,
    },
};
use mallard_source::Location;
use serde_json::{Value, json};

use fixture::stack;

const SQL: &str = "SELECT n FROM `/Demo/numbers` WHERE CURRENT_DATE IS NOT NULL LIMIT 4";

fn open(
    composition: Composition,
    store: Store,
    cx: &mut TestAppContext,
) -> (WindowHandle<Root>, Entity<MallardWindow>) {
    cx.executor().allow_parking();
    cx.update(|cx| {
        gpui_kit::init(cx);
        app::init(composition, cx);
        let (window, view) = gpui_kit::open_window(
            app::window_options(WindowBounds::Windowed(Bounds {
                origin: Default::default(),
                size: size(px(1280.), px(820.)),
            })),
            cx,
            |w, cx| cx.new(|cx| MallardWindow::open(None, store, w, cx)),
        )
        .unwrap();
        (window.downcast::<Root>().unwrap(), view)
    })
}

#[track_caller]
fn wait(cx: &mut TestAppContext, seconds: u64, mut ready: impl FnMut(&mut TestAppContext) -> bool) {
    let start = Instant::now();
    loop {
        cx.run_until_parked();
        if ready(cx) {
            return;
        }
        assert!(
            start.elapsed() < Duration::from_secs(seconds),
            "Timed out waiting for the desktop"
        );
        std::thread::sleep(Duration::from_millis(15));
    }
}

fn press(window: WindowHandle<Root>, key: &str, cx: &mut TestAppContext) {
    cx.update_window(window.into(), |_, w, cx| {
        w.render_frame(cx);
        w.press(key, cx);
    })
    .unwrap();
    cx.run_until_parked();
}

fn run(
    composition: Composition,
    url: &str,
    token: &str,
    sql: &str,
    live: bool,
    cx: &mut TestAppContext,
) {
    let timeout = if live { 240 } else { 10 };
    keychain::use_memory_for_tests();
    let dir = tempfile::tempdir().unwrap();
    let store = Store::at(dir.path().join("state.json"));
    let journal = dir.path().join("journal.json");
    let owner = json!({"kind":"grant","name":"analyst","deniedSchemas":["internal"]});
    if !live {
        let existing = json!([{
            "source": {"lake": "https://lake.example"},
            "journey": {
                "id": "00000000-0000-4000-8000-000000000001",
                "question": "Earlier question",
                "startedBy": owner,
                "startedAt": "2026-01-01T00:00:00Z",
                "finishedAt": null,
                "stepIds": []
            },
            "steps": []
        }]);
        std::fs::write(&journal, existing.to_string()).unwrap();
    }
    assert!(
        composition.agents.is_none() && composition.sql.is_none() && composition.engine.is_none()
    );
    assert!(
        composition
            .features
            .iter()
            .all(|f| f.saved_queries().is_empty())
    );
    assert_eq!(composition.connectors.len(), 1);
    let connector = &composition.connectors[0];
    assert_eq!(connector.kind(), "foundry");
    let (window, view) = open(composition, store, cx);
    cx.update_window(window.into(), |_, w, cx| {
        let app = view.read(cx);
        assert!(app.source(cx).is_none());
        w.render_frame(cx);
        for id in [
            "add-server",
            "open-duckdb-file",
            "back-to-sources",
            "session-error",
        ] {
            assert!(w.try_find(id).is_none(), "{id}");
        }
        let url = w.find("connect-foundry-url").bounds();
        let token = w.find("connect-foundry-token").bounds();
        let submit = w.find("connect-foundry-confirm").bounds();
        assert_eq!(url.size.width, token.size.width);
        assert!(url.bottom() < token.top());
        assert!(token.bottom() < submit.top());
        assert_eq!(submit.right(), token.right());
    })
    .unwrap();
    cx.run_until_parked();
    cx.update_window(window.into(), |_, w, cx| {
        let picker = view.read(cx).source_picker.clone();
        let form = picker.read(cx).form.as_ref().unwrap();
        let (address, password) = (form.address.clone(), form.token.clone().unwrap());
        address.update(cx, |f, cx| f.set_value(url, w, cx));
        password.update(cx, |f, cx| f.set_value(token, w, cx));
        picker.update(cx, |picker, cx| picker.submit(w, cx));
    })
    .unwrap();
    wait(cx, timeout, |cx| {
        cx.update(|cx| {
            let app = view.read(cx);
            if let Some(form) = &app.source_picker.read(cx).form
                && let Some(error) = &form.error
            {
                panic!("Foundry connection failed: {error}");
            }
            matches!(app.catalog, CatalogState::Ready(_))
        })
    });
    let tab = cx
        .update_window(window.into(), |_, w, cx| {
            view.update(cx, |app, cx| app.show_page(Page::Explore, w, cx));
            let app = view.read(cx);
            assert_eq!(app.shown().kind(), "foundry");
            app.active_tab().clone()
        })
        .unwrap();
    if !live {
        for (root, child) in [("Datasets", "Demo"), ("Ontology", "Retail")] {
            cx.update_window(window.into(), |_, w, cx| {
                w.render_frame(cx);
                let tree = view.read(cx).tree.read(cx);
                let index = (0..)
                    .map_while(|i| tree.entry(i))
                    .position(|e| e.item().label == root)
                    .unwrap();
                w.click(("catalog", index), cx);
            })
            .unwrap();
            wait(cx, timeout, |cx| {
                cx.update(|cx| {
                    let tree = view.read(cx).tree.read(cx);
                    (0..)
                        .map_while(|i| tree.entry(i))
                        .any(|e| e.item().label == child)
                })
            });
        }
    }
    cx.update_window(window.into(), |_, w, cx| {
        tab.update(cx, |tab, cx| {
            tab.editor
                .update(cx, |editor, cx| editor.set_value(sql.to_owned(), w, cx));
            tab.run(cx);
        });
    })
    .unwrap();
    wait(cx, timeout, |cx| cx.update(|cx| !tab.read(cx).is_running()));
    cx.update_window(window.into(), |_, w, cx| {
        if let mallard_desktop_shell::workbench::tab::RunState::Failed(error) =
            &tab.read(cx).run_state
        {
            panic!("Foundry query failed: {error}");
        }
        let (columns, rows) = tab.read(cx).table.read(cx).dump(cx);
        assert_eq!(columns, ["n"]);
        if live {
            assert_eq!(rows, [["42"]]);
        } else {
            assert_eq!(rows, [["0"], ["1"], ["2"], ["3"]]);
            let (status, _) = tab.read(cx).status_line(cx);
            assert!(
                status.contains("CURRENT_DATE") && !status.contains(" · cached"),
                "{status}"
            );
            let mallard_desktop_shell::workbench::tab::RunState::Done { took, .. } =
                tab.read(cx).run_state
            else {
                panic!("missing completed query")
            };
            assert_eq!(view.read(cx).history[0].took_ms, took.as_millis() as u64);
            w.render_frame(cx);
            let search = w.find("catalog-search").bounds();
            let reload = w.find("reload-catalog").bounds();
            assert!(reload.left() >= search.right());
            assert!(reload.right() <= w.find("sidebar").bounds().right());
            assert!(w.try_find("export-options").is_none());
            assert!(
                !gpui_kit::base::test_support::texts(w)
                    .iter()
                    .any(|t| t.visible() && matches!(t.text(), "Catalog" | "Summary" | "Summarize"))
            );
            let grid = tab.read(cx).table.read(cx).delegate();
            assert!(grid.column(0, cx).sort.is_none());
        }
    })
    .unwrap();
    if !live {
        for command in [
            "Show completions",
            "Summarize table",
            "Filter by catalog column",
        ] {
            press(window, keys::PALETTE, cx);
            cx.update_window(window.into(), |_, w, cx| w.input(command, cx))
                .unwrap();
            cx.run_until_parked();
            cx.update_window(window.into(), |_, w, cx| {
                w.render_frame(cx);
                assert!(w.try_find("no-matching-commands").is_some(), "{command}");
            })
            .unwrap();
            press(window, "escape", cx);
        }
        let source = cx.update(|cx| view.read(cx).source(cx).unwrap());
        let browser = source.browser().unwrap();
        mallard_desktop_shell::runtime::handle().block_on(async {
            let table = browser.resource("/Demo/numbers").await.unwrap();
            browser.columns(&table).await.unwrap();
        });
        assert_eq!(browser.schema_cache().entries, 1);
        assert_eq!(browser.schema_cache().hits, 0);
        press(window, keys::INSPECT, cx);
        press(window, keys::COPY_VALUE, cx);
        cx.update(|cx| {
            assert_eq!(tab.read(cx).inspector_text(cx), "0");
            assert_eq!(
                cx.read_from_clipboard().unwrap().text().as_deref(),
                Some("0")
            );
        });
        press(window, "escape", cx);
    }
    press(window, keys::ASK, cx);
    if !live {
        cx.update_window(window.into(), |_, w, cx| {
            w.render_frame(cx);
            assert_eq!(w.find("bill-model").label(), Some("Gemini 4 Neon"));
            w.click("bill-model", cx);
        })
        .unwrap();
        cx.run_until_parked();
        cx.update_window(window.into(), |_, w, cx| {
            w.render_frame(cx);
            let mut menu = w.within("popup-menu");
            let openai = (0usize..)
                .map_while(|i| menu.try_find(i))
                .position(|row| row.label() == Some("OpenAI"))
                .unwrap();
            menu.hover(openai, cx);
        })
        .unwrap();
        cx.executor().advance_clock(Duration::from_millis(500));
        cx.run_until_parked();
        for key in ["left", "enter"] {
            press(window, key, cx);
        }
        cx.update_window(window.into(), |_, w, cx| {
            w.render_frame(cx);
            let selected = w.find("bill-model");
            assert_ne!(selected.label().unwrap(), "Gemini 4 Neon");
            assert!(!selected.bounds().intersects(&w.find("send-ask").bounds()));
        })
        .unwrap();
        std::fs::remove_file(&journal).unwrap();
        std::fs::create_dir(&journal).unwrap();
    }
    cx.update_window(window.into(), |_, w, cx| {
        w.input(
            &format!("Run this exact query once. Report the numeric result and record it with the step you used. {sql}"),
            cx,
        );
        w.press("enter", cx);
    })
    .unwrap();
    if !live {
        wait(cx, timeout, |cx| {
            cx.update_window(window.into(), |_, w, cx| {
                w.render_frame(cx);
                w.try_find("recover-session").is_some()
            })
            .unwrap()
        });
        std::fs::remove_dir(&journal).unwrap();
        cx.update_window(window.into(), |_, w, cx| w.click("recover-session", cx))
            .unwrap();
        assert!(journal.is_file());
    }
    wait(cx, timeout, |_| {
        let notebook = Journal::open(Some(journal.clone()));
        let Some(answer) = notebook.journeys().find(|j| j.answer.is_some()) else {
            return false;
        };
        let detail = notebook.detail(answer.id).unwrap();
        assert_eq!(notebook.source(answer.id).unwrap().kind(), "foundry");
        if live {
            assert!(answer.answer.as_ref().unwrap().contains("42"));
        }
        assert!(!answer.step_ids.is_empty());
        assert!(answer.step_ids.iter().all(|id| {
            detail
                .steps
                .iter()
                .any(|s| s.started.id == *id && s.outcome.error.is_none())
        }));
        true
    });
    if !live {
        wait(cx, timeout, |cx| {
            cx.update_window(window.into(), |_, w, cx| {
                w.render_frame(cx);
                let texts = gpui_kit::base::test_support::texts(w);
                let visible = |s| texts.iter().any(|t| t.visible() && t.text().contains(s));
                if !visible("Four rows") || w.try_find("send-ask").is_none() {
                    return false;
                }
                assert!(w.try_find(("tool", 1usize)).is_some());
                assert!(!visible("Record the answer"));
                true
            })
            .unwrap()
        });
        cx.update_window(window.into(), |_, w, cx| {
            let source = view.read(cx).source(cx).unwrap();
            assert_eq!(source.browser().unwrap().schema_cache().hits, 1);
            w.click("nav-bill", cx);
        })
        .unwrap();
        wait(cx, timeout, |cx| {
            cx.update_window(window.into(), |_, w, cx| {
                w.render_frame(cx);
                if w.try_find("bill-open-step").is_none() {
                    return false;
                }
                let texts = gpui_kit::base::test_support::texts(w);
                assert!(
                    texts
                        .iter()
                        .any(|text| text.visible()
                            && text.text().contains("CURRENT_DATE may prevent"))
                );
                let evidence = w.find("bill-graph").bounds();
                let query = w.find("bill-step-detail").bounds();
                assert_eq!(query.top(), evidence.top());
                assert!(w.try_find("bill-answer").is_none());
                true
            })
            .unwrap()
        });
        let written: Value = serde_json::from_slice(&std::fs::read(journal).unwrap()).unwrap();
        assert_eq!(written[0]["source"], json!({"lake":"https://lake.example"}));
        assert_eq!(written[0]["journey"]["startedBy"], owner);
    }
}

fn respond(request: &str) -> (u16, String, Vec<u8>) {
    if request.starts_with("GET /api/v2/filesystem/spaces") {
        stack::json(
            200,
            r#"{"data":[{"rid":"demo","path":"/Demo","displayName":"Demo"}]}"#,
        )
    } else if request.starts_with("GET /api/v2/ontologies") {
        stack::json(
            200,
            r#"{"data":[{"rid":"shop","apiName":"retail","displayName":"Retail"}]}"#,
        )
    } else {
        fixture::numbers(request, SQL)
    }
}

#[gpui_kit::test]
fn a_fresh_window_browses_foundry_renders_arrow_and_reopens_bills_answer(cx: &mut TestAppContext) {
    let (url, seen) = stack::serve(respond);

    let app = mallard_foundry::composition();
    assert_eq!(app.models.first().unwrap().kind(), Kind::FoundryToken);
    run(app, &url, stack::TOKEN, SQL, false, cx);
    assert!(
        seen.lock()
            .unwrap()
            .iter()
            .any(|r| r.starts_with("POST /api/v2/llm/proxy/openai/"))
    );
    assert_eq!(
        seen.lock()
            .unwrap()
            .iter()
            .filter(|r| r.starts_with("POST /api/v2/sqlQueries/execute") && r.contains(SQL))
            .count(),
        2
    );
}

#[gpui_kit::test]
fn a_tab_for_an_unavailable_source_cannot_run_on_the_current_stack(cx: &mut TestAppContext) {
    keychain::use_memory_for_tests();
    let dir = tempfile::tempdir().unwrap();
    let store = Store::at(dir.path().join("state.json"));
    let (url, seen) = stack::serve(|_| stack::json(200, r#"{"data":[]}"#));
    Account::FoundryToken { stack: url.clone() }
        .store(stack::TOKEN)
        .unwrap();
    let foundry = Location::new("foundry", url);
    let unknown = Location::new("other", "other.example");
    store
        .save(
            1,
            &Saved {
                tabs: vec![
                    SavedTab {
                        title: "Keep".into(),
                        sql: "SELECT 12345".into(),
                        source: Some(unknown.clone()),
                        path: None,
                    },
                    SavedTab {
                        title: "Uses the session source".into(),
                        sql: "SELECT 123456".into(),
                        source: None,
                        path: None,
                    },
                ],
                sources: vec![unknown.clone(), foundry],
                source: Some(unknown.clone()),
                ..Saved::default()
            },
        )
        .unwrap();
    let (_, view) = open(mallard_foundry::composition(), store.clone(), cx);
    cx.run_until_parked();
    let saved = cx.update(|cx| {
        let app = view.read(cx);
        assert!(
            app.tabs
                .iter()
                .all(|t| !t.read(cx).sql(cx).contains("12345"))
        );
        app.saved(cx)
    });
    store.save(10, &saved).unwrap();
    let (reopened, error) = store.restore();
    assert!(error.is_none());
    assert!(reopened.sources.contains(&unknown));
    for sql in ["SELECT 12345", "SELECT 123456"] {
        assert!(
            reopened
                .tabs
                .iter()
                .any(|t| t.sql == sql && t.source.as_ref() == Some(&unknown))
        );
    }
    assert!(!seen.lock().unwrap().iter().any(|r| r.contains("12345")));
}

#[gpui_kit::test]
#[ignore = "queries a live Foundry stack and calls its model proxy"]
fn query_and_ask_bill_through_foundry(cx: &mut TestAppContext) {
    let url = std::env::var("FOUNDRY_URL").unwrap();
    let token = std::env::var("FOUNDRY_TOKEN").unwrap_or_else(|_| {
        Account::FoundryToken { stack: url.clone() }
            .secret()
            .unwrap()
            .unwrap()
            .expose()
            .to_owned()
    });
    run(
        mallard_foundry::composition(),
        &url,
        &token,
        "SELECT 42 AS n LIMIT 1",
        true,
        cx,
    );
}
