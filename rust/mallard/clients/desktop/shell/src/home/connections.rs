use std::time::Duration;

use gpui_kit::*;
use mallard_source::Location;

use crate::composition::composition;

use super::status::Line;

const PATIENCE: Duration = Duration::from_secs(6);

pub(crate) enum Connections {
    Checking,
    Checked(Vec<(Location, bool)>),
}

pub(crate) fn check(sources: Vec<Location>, cx: &App) -> Task<Vec<(Location, bool)>> {
    let comp = composition(cx);
    let opened: Vec<_> = sources
        .into_iter()
        .map(|location| {
            let source = comp.open(&location).ok();
            (location, source)
        })
        .collect();
    cx.background_spawn(crate::runtime::enter(async move {
        let checks: Vec<_> = opened
            .into_iter()
            .map(|(location, source)| {
                tokio::spawn(async move {
                    let answered = match source {
                        Some(source) => tokio::time::timeout(PATIENCE, source.check())
                            .await
                            .is_ok_and(|checked| checked.is_ok()),
                        None => false,
                    };
                    (location, answered)
                })
            })
            .collect();
        let mut checked = vec![];
        for check in checks {
            if let Ok(result) = check.await {
                checked.push(result);
            }
        }
        checked
    }))
}

impl Connections {
    pub(crate) fn line(&self, cx: &App) -> Line {
        let comp = composition(cx);
        let Connections::Checked(checked) = self else {
            return Line::Pending("Checking connections…".into());
        };
        let silent: Vec<&Location> = checked
            .iter()
            .filter(|(_, answered)| !answered)
            .map(|(location, _)| location)
            .collect();
        match silent.as_slice() {
            [] => {}
            [one] => return Line::Trouble(format!("{} isn’t answering", comp.name(one)).into()),
            many => {
                return Line::Trouble(format!("{} sources aren’t answering", many.len()).into());
            }
        }
        let parts: Vec<String> = comp
            .connectors
            .iter()
            .filter_map(|connector| {
                let n = checked
                    .iter()
                    .filter(|(l, _)| l.kind() == connector.kind())
                    .count();
                (n > 0).then(|| connector.count(n)).flatten()
            })
            .collect();
        Line::Plain(parts.join(" · ").into())
    }
}
