use super::*;

impl QueryTab {
    pub fn set_checker(&mut self, checker: Checker, cx: &mut Context<Self>) {
        let words = checker.words;
        self.editor.update(cx, |editor, _| {
            editor.lsp_mut().completion_provider = Some(Rc::new(SqlCompletion(words)));
        });
        self.checker = Some(checker.sql);
        self.schedule_check(Duration::ZERO, cx);
    }

    pub(crate) fn clear_checker(&mut self, cx: &mut Context<Self>) {
        self.checker = None;
        self.check_task = Task::ready(());
        let text = self.editor.read(cx).text().clone();
        self.editor.update(cx, |editor, cx| {
            editor.lsp_mut().completion_provider = None;
            if let Some(set) = editor.diagnostics_mut() {
                set.reset(&text);
            }
            cx.notify();
        });
        self.check = None;
        cx.notify();
    }

    pub fn schedule_check(&mut self, delay: Duration, cx: &mut Context<Self>) {
        let Some(checker) = self.checker.clone() else {
            return;
        };
        let text = self.editor.read(cx).text().clone();
        self.check_task = cx.spawn(async move |this, cx| {
            cx.background_executor().timer(delay).await;
            let sql = text.to_string();
            let (outcome, params) = cx
                .background_spawn(async move { checker.check(&sql) })
                .await;
            _ = this.update(cx, |this, cx| {
                this.param_count = params;
                this.show_check(&text, outcome, cx)
            });
        });
    }

    fn show_check(&mut self, text: &Rope, outcome: Outcome, cx: &mut Context<Self>) {
        let diagnostics: Vec<Diagnostic> = match &outcome {
            Outcome::Problems(problems) => problems
                .iter()
                .map(|p| {
                    Diagnostic::new(span_range(text, &p.span), p.message.clone())
                        .with_severity(DiagnosticSeverity::Error)
                })
                .collect(),
            _ => vec![],
        };
        self.editor.update(cx, |editor, cx| {
            if let Some(set) = editor.diagnostics_mut() {
                set.reset(text);
                set.extend(diagnostics);
            }
            cx.notify();
        });
        self.check = Some(outcome);
        cx.notify();
    }

    pub(super) fn render_check(&self, cx: &mut Context<Self>) -> AnyElement {
        let theme = tokens(cx);
        let (text, color): (SharedString, Hsla) = match &self.check {
            None | Some(Outcome::Ok(_)) => ("".into(), theme.text_muted()),
            Some(Outcome::NotChecked(why)) => (
                format!("Not checked here: {why}").into(),
                theme.text_muted(),
            ),
            Some(Outcome::Problems(problems)) => {
                let more = match problems.len() {
                    1 => String::new(),
                    n => format!(" (and {} more)", n - 1),
                };
                (
                    format!("{}{more}", problems[0].message).into(),
                    theme.danger(),
                )
            }
        };
        div()
            .id("check-status")
            .test_support()
            .flex_1()
            .min_w_0()
            .truncate()
            .text_sm()
            .text_color(color)
            .when(!text.is_empty(), |el| {
                el.tooltip(crate::app::layout::full_text(text.clone()))
            })
            .child(text)
            .into_any_element()
    }
}

fn span_range(text: &Rope, span: &Span) -> std::ops::Range<lsp_types::Position> {
    match *span {
        Span::Bytes(start, end) => text.offset_to_position(start)..text.offset_to_position(end),
        Span::Line(line) => {
            let row = line
                .saturating_sub(1)
                .min(text.lines_len().saturating_sub(1));
            let s = text.to_string();
            let len = s
                .split('\n')
                .nth(row)
                .map_or(0, |l| l.encode_utf16().count());
            lsp_types::Position::new(row as u32, 0)
                ..lsp_types::Position::new(row as u32, len as u32)
        }
    }
}
