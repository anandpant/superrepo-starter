use std::sync::Arc;

use anyhow::{Context as _, Result};
use gpui_kit::assets::IconName;
use mallard_agent_loop::{ModelRef, Secret};
use mallard_desktop_shell::{
    art::lab::Lab,
    composition::{AddAction, AddForm, Connector, ModelChoice, ModelProvider},
    sources::accounts::{Account, Kind},
};
use mallard_foundry_auth::stack_url;
use mallard_source::SourceRef;
use mallard_source_foundry::{Foundry, KIND};

pub struct FoundryConnector;

impl Connector for FoundryConnector {
    fn kind(&self) -> &'static str {
        KIND
    }

    fn icon(&self) -> IconName {
        IconName::Cloud
    }

    fn name(&self, _: &str) -> String {
        "Foundry".into()
    }

    fn count(&self, _: usize) -> Option<String> {
        Some("Foundry".into())
    }

    fn add(&self) -> AddAction {
        AddAction {
            id: "connect-foundry",
            first_run: "Connect Palantir Foundry",
            menu: "Add Foundry stack…",
            icon: IconName::Cloud,
            menu_icon: IconName::Plug,
            art: Some(Lab::Palantir),
        }
    }

    fn form(&self) -> AddForm {
        AddForm::Token {
            title: "Connect Palantir Foundry",
            field: "Foundry stack URL",
            account: Kind::FoundryToken,
        }
    }

    fn cache_hint(&self, sql: &str) -> Option<String> {
        mallard_source_foundry::cache_risk(sql)
            .map(|name| format!("{name} may prevent result caching"))
    }

    fn normalize(&self, typed: &str) -> Result<String> {
        stack_url(typed)
    }

    fn account(&self, address: &str) -> Option<Account> {
        Some(Account::FoundryToken {
            stack: address.to_owned(),
        })
    }

    fn missing_secret(&self) -> &'static str {
        "There’s no saved Foundry token for this stack."
    }

    fn open(&self, address: &str, secret: Option<&Secret>) -> Result<SourceRef> {
        let token = secret.context("There’s no saved Foundry token for this stack.")?;
        Ok(Arc::new(Foundry::new(address, token.expose())?))
    }
}

pub struct FoundryModels;

impl ModelProvider for FoundryModels {
    fn kind(&self) -> Kind {
        Kind::FoundryToken
    }

    fn models(&self) -> Vec<ModelChoice> {
        use mallard_model_foundry::{Lifecycle, Provider};
        mallard_model_foundry::models()
            .into_iter()
            .map(|model| {
                let (maker, lab) = match model.provider {
                    Provider::Anthropic => ("Anthropic", Some(Lab::Claude)),
                    Provider::Openai => ("OpenAI", Some(Lab::OpenAi)),
                    Provider::Google | Provider::Gemma => ("Google", None),
                    Provider::Xai => ("xAI", None),
                    Provider::Amazon => ("Amazon", Some(Lab::Aws)),
                    Provider::Deepseek => ("DeepSeek", None),
                    Provider::Nvidia => ("NVIDIA", None),
                    Provider::Qwen => ("Qwen", None),
                    Provider::Moonshot => ("Moonshot", None),
                    Provider::Zai => ("Z.ai", None),
                    Provider::Inkling => ("Inkling", None),
                };
                ModelChoice {
                    id: model.id,
                    name: model.display_name,
                    maker,
                    lab,
                    experimental: model.lifecycle == Lifecycle::Experimental,
                }
            })
            .collect()
    }

    fn account(&self, address: Option<&str>) -> Result<Account> {
        Ok(Account::FoundryToken {
            stack: stack_url(address.unwrap_or_default())?,
        })
    }

    fn connect(&self, account: &Account, secret: Secret, model: &str) -> Result<ModelRef> {
        let stack = account
            .address()
            .context("Connect Foundry before asking Bill through it.")?;
        mallard_model_foundry::connect(stack, secret, model)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_connector_and_the_model_share_one_keychain_entry() {
        let stack = FoundryConnector
            .normalize("stack.example.com/workspace")
            .unwrap();
        assert_eq!(stack, "https://stack.example.com");
        assert_eq!(
            FoundryConnector.account(&stack),
            FoundryModels
                .account(Some("https://stack.example.com/"))
                .ok()
        );
    }
}
