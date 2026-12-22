use super::*;

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum ResultView {
    Rows,
    Summary,
}

impl QueryTab {
    pub fn shown_grid(&self) -> &Entity<TableState<ResultGrid>> {
        match self.view {
            ResultView::Rows => &self.table,
            ResultView::Summary => &self.summary,
        }
    }

    pub fn show_view(&mut self, view: ResultView, window: &mut Window, cx: &mut Context<Self>) {
        self.view = view;
        self.close_inspector(window, cx);
        if view == ResultView::Summary {
            self.summarize(cx);
        }
    }

    pub(crate) fn summarize(&mut self, cx: &mut Context<Self>) {
        let grid = self.table.read(cx).delegate();
        let summary = self.summary.read(cx).delegate();
        if summary.running || summary.result.is_some() {
            return;
        }
        let (Some(result), Some(stored)) = (&grid.result, grid.stored()) else {
            return;
        };
        let schema = result.schema.clone();
        let stored = match stored {
            Ok(stored) => stored.clone(),
            Err(why) => {
                if summary.notice.is_some() {
                    return;
                }
                let problem = Problem::new(
                    format!("Couldn’t summarize these rows locally. {why}"),
                    "Edit query",
                    Command::FocusEditor,
                );
                self.summary.update(cx, |s, cx| {
                    s.delegate_mut().notice = Some(problem);
                    s.refresh(cx);
                });
                return;
            }
        };
        let Some(engine) = crate::composition::composition(cx).engine.clone() else {
            return;
        };
        self.summary.update(cx, |summary, cx| {
            summary.delegate_mut().clear();
            summary.delegate_mut().running = true;
            cx.notify();
        });
        let task = cx.background_spawn(async move {
            let (schema, batches) = stored.summarize(&schema)?;
            let kept = engine
                .store(&schema, &batches)
                .map_err(|e| SharedString::from(format!("{e:#}")));
            anyhow::Ok((schema, batches, kept))
        });
        self.summary_task = cx.spawn(async move |this, cx| {
            let summarized = task.await;
            _ = this.update(cx, |this, cx| {
                this.summary.update(cx, |summary, cx| {
                    let grid = summary.delegate_mut();
                    grid.running = false;
                    match summarized {
                        Ok((schema, batches, kept)) => {
                            grid.show(ResultSet::new(schema, batches), Some(kept))
                        }
                        Err(e) => {
                            grid.notice = Some(Problem::new(
                                format!("Couldn’t summarize these rows. {e:#}"),
                                "Retry summary",
                                Command::RetrySummary,
                            ))
                        }
                    }
                    summary.refresh(cx);
                });
            });
        });
    }
}
