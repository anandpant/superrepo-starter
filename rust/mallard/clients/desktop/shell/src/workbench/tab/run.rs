use super::*;

pub const MAX_ROWS: u32 = 100_000;

pub fn read(label: &str, sql: &str, params: &[serde_json::Value]) -> Query {
    Query {
        sql: sql.to_owned(),
        params: params.to_vec(),
        label: Some(label.to_owned()),
        max_rows: Some(MAX_ROWS),
        truncate: true,
        ..Query::default()
    }
}

struct CompletedRun {
    reply: Reply,
    took: Duration,
    stored: Option<Result<Stored, SharedString>>,
    replay: Option<ReadAt>,
}

pub enum RunState {
    Idle,
    Running {
        started: Instant,
    },
    Done {
        rows: usize,
        took: Duration,
        snapshot: Option<i64>,
        cached: bool,
        cache_hint: Option<String>,
        truncated: bool,
        replay: Option<ReadAt>,
    },
    Failed(Problem),
    Cancelled,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Tone {
    Plain,
    Warning,
}

impl QueryTab {
    pub fn is_running(&self) -> bool {
        matches!(self.run_state, RunState::Running { .. })
    }

    pub(crate) fn rerun(
        &mut self,
        params: &[serde_json::Value],
        journey: Option<Box<dyn Replay>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.takes_parameters() {
            self.param_count = params.len();
            self.ensure_param_fields(window, cx);
            for (field, value) in self.params.iter().zip(params) {
                let text = match value {
                    serde_json::Value::Null => String::new(),
                    serde_json::Value::String(text) => text.clone(),
                    scalar => scalar.to_string(),
                };
                field.update(cx, |field, cx| field.set_value(text, window, cx));
            }
        }
        self.run_query(Some(params), journey, MAX_ROWS, cx);
    }

    pub fn run(&mut self, cx: &mut Context<Self>) {
        self.run_query(None, None, MAX_ROWS, cx);
    }

    pub(crate) fn preview(&mut self, cx: &mut Context<Self>) {
        self.run_query(None, None, crate::workbench::catalog::PREVIEW_ROWS, cx);
    }

    fn run_query(
        &mut self,
        saved: Option<&[serde_json::Value]>,
        journey: Option<Box<dyn Replay>>,
        max_rows: u32,
        cx: &mut Context<Self>,
    ) {
        self.editor
            .update(cx, |editor, cx| editor.dismiss_lsp_overlays(cx));
        if self.is_running() {
            return;
        }
        let editor = self.editor.read(cx);
        let selected = editor.selected_value();
        let sql = if selected.trim().is_empty() {
            editor.value()
        } else {
            selected
        }
        .to_string();
        if sql.trim().is_empty() {
            return;
        }
        let source = self.source.clone();
        let name = composition(cx).name(&self.location);
        let uses_token = composition(cx).account(&self.location).is_some();
        let engine = composition(cx).engine.clone();
        let checker = self.checker.clone();
        let replay = saved.is_some();
        let mut values = saved
            .map(<[_]>::to_vec)
            .unwrap_or_else(|| self.param_values(cx));
        let (started, at) = (Instant::now(), saved::now());
        self.run_state = RunState::Running { started };
        self.table.update(cx, |table, cx| {
            table.delegate_mut().running = true;
            cx.notify();
        });
        let task = cx.background_spawn(crate::runtime::enter({
            let sql = sql.clone();
            async move {
                let Some(source) = source else {
                    let problem = if uses_token {
                        Problem::new(format!("{name} needs a token to run this query."), "Update token", Command::UpdateToken)
                    } else {
                        Problem::new(
                            format!("Connect {name} to run this query, or choose another source."),
                            "Choose source",
                            Command::Sources,
                        )
                    };
                    return (values, Err(problem));
                };
                let needed = match &checker {
                    _ if journey.is_some() => values.len(),
                    Some(checker) => checker.parameter_count(&sql),
                    None => values.len(),
                };
                if replay && needed > values.len() {
                    let problem = Problem::new(
                        "This history entry has no saved parameter values. Enter them and run the query.",
                        "Enter parameters",
                        Command::Parameter(0),
                    );
                    return (values, Err(problem));
                }
                values.resize(needed, serde_json::Value::Null);
                let read = match journey {
                    Some(journey) => journey
                        .run(sql.clone(), values.clone())
                        .await
                        .map(|(reply, mode)| (reply, Some(mode))),
                    None => {
                        let request = Query {
                            max_rows: Some(max_rows),
                            ..read("mallard-desktop", &sql, &values)
                        };
                        source.query(request).await.map(|reply| (reply, None))
                    }
                };
                let outcome = read
                    .map_err(|error| match error.downcast_ref::<Refused>() {
                        Some(refused) => {
                            let (label, action) = match refused.status {
                                401 if uses_token => ("Update token", Command::UpdateToken),
                                401 | 403 => ("Choose source", Command::Sources),
                                408 | 429 | 500..=599 => ("Retry", Command::Run),
                                _ => ("Edit query", Command::FocusEditor),
                            };
                            Problem::new(refused.message.clone(), label, action)
                        }
                        None => Problem::new(format!("{error:#}"), "Choose source", Command::Sources),
                    })
                    .map(|(reply, mode)| {
                        let took = started.elapsed();
                        let stored = engine.map(|engine| {
                            engine
                                .store(&reply.schema, &reply.batches)
                                .map_err(|e| SharedString::from(format!("{e:#}")))
                        });
                        CompletedRun { reply, took, stored, replay: mode }
                    });
                (values, outcome)
            }
        }));
        self.run_task = cx.spawn(async move |this, cx| {
            let (params, outcome) = task.await;
            _ = this.update(cx, |this, cx| {
                this.finish(sql, params, at, started, outcome, cx)
            });
        });
        self.clock_task = cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor()
                    .timer(Duration::from_millis(100))
                    .await;
                if this.update(cx, |_, cx| cx.notify()).is_err() {
                    break;
                }
            }
        });
        cx.notify();
    }

    fn finish(
        &mut self,
        sql: String,
        params: Vec<serde_json::Value>,
        at: u64,
        started: Instant,
        outcome: Result<CompletedRun, Problem>,
        cx: &mut Context<Self>,
    ) {
        self.clock_task = Task::ready(());
        let elapsed = outcome
            .as_ref()
            .map_or_else(|_| started.elapsed(), |run| run.took);
        let (state, ran) = match outcome {
            Ok(CompletedRun {
                reply,
                took,
                stored,
                replay,
            }) => {
                let (snapshot, cached, truncated) = (
                    reply.meta.snapshot_id,
                    reply.meta.cached,
                    reply.meta.truncated,
                );
                let result = ResultSet::new(reply.schema, reply.batches);
                let rows = result.rows();
                self.table.update(cx, |table, cx| {
                    let grid = table.delegate_mut();
                    grid.show(result, stored);
                    table.clear_selection(cx);
                    table.refresh(cx);
                });
                self.inspected = None;
                self.export_note = None;
                self.summary_task = Task::ready(());
                self.summary.update(cx, |summary, cx| {
                    summary.delegate_mut().clear();
                    summary.clear_selection(cx);
                    summary.refresh(cx);
                });
                if self.view == ResultView::Summary {
                    self.summarize(cx);
                }
                (
                    RunState::Done {
                        rows,
                        took,
                        snapshot,
                        cached,
                        cache_hint: composition(cx).cache_hint(&self.location, &sql),
                        truncated,
                        replay,
                    },
                    RanOutcome::Rows { rows, truncated },
                )
            }
            Err(e) => {
                self.stop_loading(cx);
                let error = e.message.to_string();
                (RunState::Failed(e), RanOutcome::Failed { error })
            }
        };
        self.run_state = state;
        cx.emit(TabEvent::Ran(Ran {
            sql,
            params,
            at,
            took_ms: elapsed.as_millis() as u64,
            outcome: ran,
        }));
        cx.notify();
    }

    pub fn cancel(&mut self, cx: &mut Context<Self>) {
        if self.is_running() {
            self.run_task = Task::ready(());
            self.clock_task = Task::ready(());
            self.run_state = RunState::Cancelled;
            self.stop_loading(cx);
            cx.notify();
        }
    }

    pub(crate) fn clear_result(&mut self, cx: &mut Context<Self>) {
        self.run_task = Task::ready(());
        self.clock_task = Task::ready(());
        self.summary_task = Task::ready(());
        self.run_state = RunState::Idle;
        self.inspected = None;
        self.export_note = None;
        self.table.update(cx, |table, cx| {
            let grid = table.delegate_mut();
            grid.clear();
            grid.running = false;
            table.clear_selection(cx);
            table.refresh(cx);
        });
        self.summary.update(cx, |summary, cx| {
            summary.delegate_mut().clear();
            summary.clear_selection(cx);
            summary.refresh(cx);
        });
        cx.notify();
    }

    fn stop_loading(&mut self, cx: &mut Context<Self>) {
        self.table.update(cx, |table, cx| {
            table.delegate_mut().running = false;
            cx.notify();
        });
    }

    pub fn status_line(&self, cx: &App) -> (SharedString, Tone) {
        match &self.run_state {
            RunState::Running { started } => (
                format!("Running… {:.1} s", started.elapsed().as_secs_f32()).into(),
                Tone::Plain,
            ),
            RunState::Done {
                rows,
                took,
                snapshot,
                cached,
                cache_hint,
                truncated,
                replay,
            } => {
                let read_at = match (replay, snapshot) {
                    (Some(ReadAt::Recorded(id)), _) => Some(format!("recorded snapshot {id}")),
                    (Some(ReadAt::Latest), Some(snapshot)) => {
                        Some(format!("latest snapshot {snapshot}"))
                    }
                    (Some(ReadAt::AsWritten), _) => Some("time travel as written".into()),
                    (_, Some(snapshot)) => Some(format!("snapshot {snapshot}")),
                    (_, None) => None,
                };
                let mut text = format!("{} · {}", count_rows(*rows), seconds(*took));
                if let Some(read_at) = read_at {
                    text += &format!(" · {read_at}");
                }
                if *cached {
                    text += " · cached";
                } else if let Some(hint) = cache_hint {
                    text += " · ";
                    text += hint;
                }
                if !*truncated {
                    return (text.into(), Tone::Plain);
                }
                text += if *rows == MAX_ROWS as usize {
                    " · the first 100,000 rows; the result has more"
                } else {
                    " · cut at the service's row or size limit; the result has more"
                };
                (text.into(), Tone::Warning)
            }
            RunState::Idle | RunState::Failed(_)
                if self.table.read(cx).delegate().result.is_some() =>
            {
                ("Showing the previous result".into(), Tone::Warning)
            }
            RunState::Idle | RunState::Failed(_) => ("".into(), Tone::Plain),
            RunState::Cancelled => ("Cancelled".into(), Tone::Plain),
        }
    }
}

pub fn count_rows(n: usize) -> String {
    match n {
        1 => "1 row".into(),
        n => format!("{} rows", grouped(n)),
    }
}

pub fn grouped(n: usize) -> String {
    let digits = n.to_string();
    let mut out = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    out
}

pub fn seconds(d: Duration) -> String {
    if d < Duration::from_secs(1) {
        format!("{} ms", d.as_millis())
    } else {
        format!("{:.2} s", d.as_secs_f32())
    }
}
