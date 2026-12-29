use super::*;

impl QueryTab {
    pub(super) fn takes_parameters(&self) -> bool {
        self.source
            .as_ref()
            .is_some_and(|source| source.dialect() == Dialect::DuckDb)
    }

    pub fn param_values(&self, cx: &App) -> Vec<serde_json::Value> {
        self.params
            .iter()
            .map(|input| {
                let text = input.read(cx).value();
                let text = text.trim();
                if text.is_empty() {
                    return serde_json::Value::Null;
                }
                serde_json::from_str::<serde_json::Value>(text)
                    .ok()
                    .filter(|v| !v.is_object() && !v.is_array() && !v.is_string())
                    .unwrap_or_else(|| serde_json::Value::String(text.to_owned()))
            })
            .collect()
    }

    pub(super) fn ensure_param_fields(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        while self.params.len() < self.param_count {
            let n = self.params.len() + 1;
            self.params
                .push(cx.new(|cx| InputState::new(window, cx).placeholder(format!("${n}"))));
        }
    }

    pub(crate) fn focus_parameter(
        &self,
        index: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(field) = self.params.get(index) {
            self.param_scroll.scroll_to_item(index);
            window.focus(&field.focus_handle(cx), cx);
            cx.notify();
        }
    }

    pub(crate) fn focus_filter_value(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.param_count = 1;
        self.ensure_param_fields(window, cx);
        self.focus_parameter(0, window, cx);
    }
}
