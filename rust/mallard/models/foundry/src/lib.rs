use std::cmp::Reverse;

use anyhow::{Context as _, Result, anyhow};
use foundry_ai::{FoundryConfig, Lifecycle, Route, SessionId};
use mallard_agent_loop::{ModelRef, Secret};
use mallard_model_anthropic::{Anthropic, Config};

pub fn models() -> Vec<(&'static str, &'static str)> {
    let mut models: Vec<_> = foundry_ai::models()
        .iter()
        .filter(|m| m.route == Route::AnthropicMessages && m.lifecycle == Lifecycle::Ga)
        .collect();
    models.sort_by_key(|m| newest_first(m.id));
    models
        .iter()
        .map(|m| {
            let name = m.display_name;
            (m.id, name.strip_prefix("Claude ").unwrap_or(name))
        })
        .collect()
}

pub fn connect(stack: &str, token: Secret, model: &str) -> Result<ModelRef> {
    let foundry = FoundryConfig::new(stack, token.expose()).map_err(|e| anyhow!("{e}"))?;
    let model = foundry_ai::model(model).with_context(|| {
        format!("Foundry’s catalog doesn’t list {model}. Choose another model.")
    })?;
    let session = SessionId::new(uuid::Uuid::new_v4().to_string())?;
    let headers = foundry
        .headers()
        .into_iter()
        .chain([session.header()])
        .map(|(name, value)| (name.to_owned(), value.to_owned()))
        .collect();
    Ok(Box::new(Anthropic::new(Config {
        service: "Foundry",
        base_url: foundry.base_url(model.route),
        token: Secret::new(foundry.token()),
        headers,
        model: model.rid.to_owned(),
        max_tokens: 16_384,
    })?))
}

fn newest_first(id: &str) -> (usize, Reverse<Vec<u32>>) {
    let (family, version) = id
        .strip_prefix("claude-")
        .and_then(|rest| rest.split_once('-'))
        .unwrap_or((id, ""));
    let rank = ["opus", "sonnet", "haiku"]
        .iter()
        .position(|f| *f == family)
        .unwrap_or(usize::MAX);
    let version = version.split('.').map(|n| n.parse().unwrap_or(0)).collect();
    (rank, Reverse(version))
}
