use std::time::Duration;

use gpui_kit::*;
use mallard_source::{Location, Refused, SourceRef};

use crate::composition::composition;

use super::status::Line;

const PATIENCE: Duration = Duration::from_secs(6);

pub(crate) enum Connections {
    Checking,
    Checked(Vec<(Location, Status)>),
}

pub(crate) enum Status {
    Ready,
    NeedsToken,
    Unavailable,
}

pub(crate) fn check(sources: Vec<Location>, cx: &App) -> Task<Vec<(Location, Status)>> {
    let comp = composition(cx);
    let opened: Vec<_> = sources
        .into_iter()
        .map(|location| {
            let source = comp.open(&location).ok();
            let token = comp.account(&location).is_some();
            (location, source, token)
        })
        .collect();
    cx.background_spawn(crate::runtime::enter(async move {
        let checks: Vec<_> = opened
            .into_iter()
            .map(|(location, source, token)| {
                tokio::spawn(async move { (location, status(source, token).await) })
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

async fn status(source: Option<SourceRef>, uses_token: bool) -> Status {
    let Some(source) = source else {
        return if uses_token {
            Status::NeedsToken
        } else {
            Status::Unavailable
        };
    };
    match tokio::time::timeout(PATIENCE, source.check()).await {
        Ok(Ok(())) => Status::Ready,
        Ok(Err(e))
            if uses_token && e.downcast_ref::<Refused>().is_some_and(|r| r.status == 401) =>
        {
            Status::NeedsToken
        }
        _ => Status::Unavailable,
    }
}

impl Connections {
    pub(crate) fn line(&self, cx: &App) -> Line {
        let comp = composition(cx);
        let Connections::Checked(checked) = self else {
            return Line::Pending("Checking connections…".into());
        };
        let issues: Vec<_> = checked
            .iter()
            .filter(|(_, status)| !matches!(status, Status::Ready))
            .collect();
        match issues.as_slice() {
            [] => {}
            [(one, Status::NeedsToken)] => {
                return Line::Trouble(format!("Check your {} token", comp.name(one)).into());
            }
            [(one, _)] => {
                return Line::Trouble(format!("{} isn’t answering", comp.name(one)).into());
            }
            many => {
                return Line::Trouble(format!("Check {} connections", many.len()).into());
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
