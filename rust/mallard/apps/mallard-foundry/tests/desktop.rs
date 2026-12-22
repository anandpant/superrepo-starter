#[path = "../../../sources/foundry/test-support/stack.rs"]
mod stack;

use std::{
    rc::Rc,
    time::{Duration, Instant},
};

use anyhow::Result;
use gpui_kit::{
    AppContext as _, Bounds, Entity, TestAppContext, WindowBounds, WindowHandle, base::Root, px,
    size, test::TestWindowExt as _,
};
use mallard_agent_loop::{
    CancellationToken, Model, ModelRef, Secret,
    model::{AssistantMessage, Block, Request, Response, StopReason},
};
use mallard_desktop_shell::{
    app::{
        self, CatalogState, MallardWindow, Page, keys,
        saved::{Saved, SavedTab, Store},
    },
    composition::{Composition, ModelProvider},
    notebook::journal::Journal,
    sources::{
        accounts::{Account, Kind},
        keychain,
    },
};
use mallard_source::Location;
use serde_json::{Value, json};

const SQL: &str = "SELECT n FROM `/Demo/numbers` LIMIT 4";

struct Analyst;

impl ModelProvider for Analyst {
    fn kind(&self) -> Kind {
        Kind::FoundryToken
    }

    fn models(&self) -> Vec<(&'static str, &'static str)> {
        vec![("test", "Test")]
    }

    fn account(&self, address: Option<&str>) -> Result<Account> {
        Ok(Account::FoundryToken {
            stack: address.unwrap().to_owned(),
        })
    }

    fn connect(&self, _: &Account, token: Secret, model: &str) -> Result<ModelRef> {
        assert_eq!(token.expose(), stack::TOKEN);
        assert_eq!(model, "test");
        Ok(Box::new(Analyst))
    }
}

impl Model for Analyst {
    fn stream<'a>(
        &'a self,
        request: Request<'a>,
        _: &'a mut (dyn FnMut(&str) + Send),
        _: &'a CancellationToken,
    ) -> Response<'a> {
        Box::pin(async move {
            let (name, input) = match request.messages.last().unwrap().content.as_slice() {
                [Block::Text { .. }] => ("query", json!({"sql":SQL})),
                [
                    Block::ToolResult {
                        content,
                        is_error: false,
                        ..
                    },
                ] => {
                    let read: Value = serde_json::from_str(content).unwrap();
                    assert_eq!(read["rows"], json!([[0], [1], [2], [3]]));
                    (
                        "answer",
                        json!({"answer":"Four rows","stepIds":[read["stepId"]]}),
                    )
                }
                _ => panic!("Bill didn't receive the Foundry rows"),
            };
            AssistantMessage {
                content: vec![Block::ToolUse {
                    id: name.into(),
                    name: name.into(),
                    input,
                }],
                stop_reason: StopReason::ToolUse,
                ..Default::default()
            }
        })
    }
}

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
    let action = connector.add().id;
    let (window, view) = open(composition, store, cx);
    cx.update_window(window.into(), |_, w, cx| {
        let app = view.read(cx);
        assert!(app.source(cx).is_none());
        w.render_frame(cx);
        for id in ["add-server", "open-duckdb-file", "session-error"] {
            assert!(w.try_find(id).is_none(), "{id}");
        }
        w.click(action, cx);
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
        assert!(!rows.is_empty());
        if !live {
            assert_eq!(rows, [["0"], ["1"], ["2"], ["3"]]);
        }
        w.press(keys::ASK, cx);
    })
    .unwrap();
    cx.run_until_parked();
    cx.update_window(window.into(), |_, w, cx| {
        w.input(
            &format!("Run this query once and record the result with the step you used. {sql}"),
            cx,
        );
        w.press("enter", cx);
    })
    .unwrap();
    wait(cx, timeout, |_| {
        let notebook = Journal::open(Some(journal.clone()));
        let Some(answer) = notebook.journeys().find(|j| j.answer.is_some()) else {
            return false;
        };
        let detail = notebook.detail(answer.id).unwrap();
        assert_eq!(notebook.source(answer.id).unwrap().kind(), "foundry");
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
        let written: Value = serde_json::from_slice(&std::fs::read(journal).unwrap()).unwrap();
        assert_eq!(written[0]["source"], json!({"lake":"https://lake.example"}));
        assert_eq!(written[0]["journey"]["startedBy"], owner);
    }
}

#[gpui_kit::test]
fn a_fresh_window_browses_foundry_renders_arrow_and_reopens_bills_answer(cx: &mut TestAppContext) {
    let (url, seen) = stack::serve(|request| {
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
        } else if request.starts_with("POST /api/v2/sqlQueries/execute") && request.contains(SQL) {
            stack::json(200, r#"{"type":"succeeded","queryId":"numbers"}"#)
        } else if request.starts_with("GET /api/v2/sqlQueries/numbers/getResults") {
            (200, "application/octet-stream".into(), stack::arrow(4))
        } else {
            stack::json(404, r#"{"errorName":"NotFound"}"#)
        }
    });
    let mut app = mallard_foundry::composition();
    assert_eq!(app.models.first().unwrap().kind(), Kind::FoundryToken);
    app.models = vec![Rc::new(Analyst)];
    run(app, &url, stack::TOKEN, SQL, false, cx);
    assert_eq!(
        seen.lock()
            .unwrap()
            .iter()
            .filter(|r| r.contains(SQL))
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
    let dataset = std::env::var("FOUNDRY_DATASET").unwrap();
    let token = std::env::var("FOUNDRY_TOKEN").unwrap_or_else(|_| {
        Account::FoundryToken { stack: url.clone() }
            .secret()
            .unwrap()
            .unwrap()
            .expose()
            .to_owned()
    });
    let sql = format!(
        "SELECT 42 AS n FROM `{}` LIMIT 1",
        dataset.replace('`', "``")
    );
    run(mallard_foundry::composition(), &url, &token, &sql, true, cx);
}
