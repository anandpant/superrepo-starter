use gpui_kit::SharedString;
use mallard_journey::Journey;

#[derive(Clone)]
pub enum Line {
    Pending(SharedString),
    Plain(SharedString),
    Trouble(SharedString),
}

pub(crate) fn bill(loaded: bool, journeys: &[Journey]) -> Line {
    if !loaded && journeys.is_empty() {
        return Line::Pending("Counting questions…".into());
    }
    let midnight = local_midnight();
    let today = journeys
        .iter()
        .filter(|j| j.started_at.unix_timestamp() >= midnight)
        .count();
    Line::Plain(format!("{} today", plural(today, "question")).into())
}

pub fn plural(n: usize, noun: &str) -> String {
    if n == 1 {
        format!("1 {noun}")
    } else {
        format!("{n} {noun}s")
    }
}

fn local_midnight() -> i64 {
    let now = chrono::Local::now();
    now.date_naive()
        .and_hms_opt(0, 0, 0)
        .and_then(|midnight| midnight.and_local_timezone(chrono::Local).earliest())
        .map_or(now.timestamp() - 86_400, |midnight| midnight.timestamp())
}
