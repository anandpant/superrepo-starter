use serde::{Deserialize, Serialize};

use crate::{art::lab::Lab, sources::accounts::Kind};

#[derive(Debug, Clone, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", from = "Stored")]
pub enum AgentChoice {
    #[default]
    Claude,
    Codex,
    Antigravity,
    Custom(String),
    Bill {
        account: Kind,
        model: String,
    },
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
enum Stored {
    Claude,
    Codex,
    #[serde(alias = "gemini")]
    Antigravity,
    Custom(String),
    Bill(StoredBill),
    BillFoundry(String),
}

#[derive(Deserialize)]
#[serde(untagged)]
enum StoredBill {
    Model(String),
    Account { account: Kind, model: String },
}

impl From<Stored> for AgentChoice {
    fn from(stored: Stored) -> Self {
        match stored {
            Stored::Claude => Self::Claude,
            Stored::Codex => Self::Codex,
            Stored::Antigravity => Self::Antigravity,
            Stored::Custom(command) => Self::Custom(command),
            Stored::Bill(StoredBill::Account { account, model }) => Self::Bill { account, model },
            Stored::Bill(StoredBill::Model(model)) => Self::Bill {
                account: Kind::AnthropicApiKey,
                model,
            },
            Stored::BillFoundry(model) => Self::Bill {
                account: Kind::FoundryToken,
                model,
            },
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Readiness {
    Ready,
    InstallsOnFirstUse,
    Missing(&'static str),
}

impl AgentChoice {
    pub(crate) fn is_default(&self) -> bool {
        self == &Self::default()
    }

    pub fn label(&self) -> &'static str {
        match self {
            Self::Claude => "Claude Code",
            Self::Codex => "Codex",
            Self::Antigravity => "Antigravity",
            Self::Custom(_) => "Custom command",
            Self::Bill {
                account: Kind::AnthropicApiKey,
                ..
            } => "Bill (Anthropic API)",
            Self::Bill {
                account: Kind::FoundryToken,
                ..
            } => "Bill (Foundry)",
        }
    }

    pub fn lab(&self) -> Lab {
        match self {
            Self::Claude => Lab::Claude,
            Self::Codex => Lab::OpenAi,
            Self::Antigravity => Lab::Antigravity,
            Self::Custom(_) => Lab::Custom,
            Self::Bill {
                account: Kind::AnthropicApiKey,
                ..
            } => Lab::Anthropic,
            Self::Bill {
                account: Kind::FoundryToken,
                ..
            } => Lab::Palantir,
        }
    }

    pub fn bill(&self) -> Option<(Kind, &str)> {
        match self {
            Self::Bill { account, model } => Some((*account, model)),
            _ => None,
        }
    }

    pub fn same_agent(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Custom(_), Self::Custom(_)) => true,
            (Self::Bill { account, .. }, Self::Bill { account: other, .. }) => account == other,
            _ => self == other,
        }
    }
}
