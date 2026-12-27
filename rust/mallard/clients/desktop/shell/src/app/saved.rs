use std::{
    fs,
    io::ErrorKind,
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
    time::{SystemTime, UNIX_EPOCH},
};

use anyhow::Context as _;
use mallard_source::Location;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use crate::{
    ask::agents::AgentChoice,
    plain_errors::{file_cause, json_cause, short_path},
    sources::accounts::Account,
};

pub const HISTORY: usize = 500;

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Saved {
    pub tabs: Vec<SavedTab>,
    pub active: usize,
    pub history: Vec<Ran>,
    pub sources: Vec<Location>,
    pub source: Option<Location>,
    #[serde(skip_serializing_if = "AgentChoice::is_default")]
    pub agent: AgentChoice,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub accounts: Vec<Account>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub appearance: Option<Appearance>,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Appearance {
    Light,
    Dark,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SavedTab {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub path: Option<PathBuf>,
    pub title: String,
    pub sql: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source: Option<Location>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Ran {
    pub sql: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub params: Vec<serde_json::Value>,
    pub at: u64,
    pub took_ms: u64,
    pub outcome: RanOutcome,
}

impl Ran {
    pub fn first_line(&self) -> &str {
        self.sql
            .lines()
            .map(str::trim)
            .find(|line| !line.is_empty())
            .unwrap_or_default()
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum RanOutcome {
    Rows { rows: usize, truncated: bool },
    Failed { error: String },
}

pub fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

#[derive(Debug, Clone)]
pub struct Store {
    path: Option<PathBuf>,
    startup_issue: Option<String>,
    written: Arc<Mutex<Option<u64>>>,
    _lock: Option<Arc<fs::File>>,
}

impl Store {
    pub fn standard() -> Self {
        match dirs::data_dir() {
            Some(dir) => Self::in_data_dir(&dir),
            None => Self {
                startup_issue: Some(
                    "Couldn’t locate your data folder. Check your account’s data directory and reopen Mallard to save this session.".into()
                ),
                ..Self::none()
            },
        }
    }

    fn in_data_dir(data: &Path) -> Self {
        let dir = data.join("mallard");
        let path = dir.join("state.json");
        let lock = match lock_profile(&dir) {
            Ok(file) => file,
            Err(e) => {
                let message = if e.kind() == ErrorKind::WouldBlock {
                    "Another Mallard window is using this profile. Saving is paused. Close both apps and reopen the one you want.".to_owned()
                } else {
                    format!(
                        "Couldn’t lock the saved session. {} Check folder permissions and reopen Mallard. Saving is paused.",
                        file_cause(&e)
                    )
                };
                return Self {
                    startup_issue: Some(message),
                    ..Self::none()
                };
            }
        };
        if let Err(e) = migrate_state(data, &path) {
            return Self {
                startup_issue: Some(format!(
                    "Couldn’t move the saved session to {}. {} Check folder permissions and reopen Mallard. Saving is paused.",
                    short_path(&path),
                    file_cause(&e)
                )),
                ..Self::none()
            };
        }
        Self {
            _lock: Some(Arc::new(lock)),
            ..Self::at(path)
        }
    }

    pub fn at(path: impl Into<PathBuf>) -> Self {
        Self::new(Some(path.into()))
    }

    pub fn none() -> Self {
        Self::new(None)
    }

    fn new(path: Option<PathBuf>) -> Self {
        Self {
            path,
            startup_issue: None,
            written: Arc::new(Mutex::new(Some(0))),
            _lock: None,
        }
    }

    pub fn restore(&self) -> (Saved, Option<String>) {
        let Some(path) = &self.path else {
            return (Saved::default(), self.startup_issue.clone());
        };
        let problem = match std::fs::read(path) {
            Err(e) if e.kind() == ErrorKind::NotFound => return (Saved::default(), None),
            Err(e) => {
                *self.written.lock().unwrap_or_else(|e| e.into_inner()) = None;
                return (
                    Saved::default(),
                    Some(format!(
                        "Couldn’t read the saved session at {}. {} Check file permissions and reopen Mallard. Saving is paused.",
                        short_path(path),
                        file_cause(&e)
                    )),
                );
            }
            Ok(bytes) => match serde_json::from_slice(&bytes).and_then(|mut value: Value| {
                migrate_servers(&mut value);
                let legacy = value["accounts"].as_array().is_some_and(|accounts| {
                    accounts
                        .iter()
                        .any(|a| a["kind"] == "foundryToken" && a["name"] == "foundry-token")
                });
                serde_json::from_value::<Saved>(value).map(|saved| (saved, legacy))
            }) {
                Ok((saved, legacy)) => {
                    if legacy && let Err(e) = Account::migrate_foundry(&saved.accounts) {
                        return (saved, Some(format!("Couldn’t move the Foundry token. {e}")));
                    }
                    return (saved, None);
                }
                Err(e) => e,
            },
        };
        let aside = path.with_extension("json.unreadable");
        let backed_up = fs::hard_link(path, &aside).and_then(|()| fs::remove_file(path));
        let message = if backed_up.is_ok() {
            format!(
                "Couldn’t restore the saved session. {} A fresh session is open, and the original is at {} for recovery.",
                json_cause(&problem),
                short_path(&aside)
            )
        } else {
            *self.written.lock().unwrap_or_else(|e| e.into_inner()) = None;
            format!(
                "Couldn’t restore or back up {}. Move the unreadable file to a safe location and reopen Mallard. Saving is paused.",
                short_path(path)
            )
        };
        (Saved::default(), Some(message))
    }

    pub(crate) fn journal_path(&self) -> Option<PathBuf> {
        Some(self.path.as_ref()?.with_file_name("journal.json"))
    }

    pub(crate) fn saving_paused(&self) -> bool {
        self.startup_issue.is_some()
            || self
                .written
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .is_none()
    }

    pub(crate) fn last_saved(&self) -> u64 {
        self.written
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .unwrap_or(0)
    }

    pub fn save(&self, seq: u64, saved: &Saved) -> anyhow::Result<()> {
        if let Some(issue) = &self.startup_issue {
            anyhow::bail!("{issue}");
        }
        let Some(path) = &self.path else {
            return Ok(());
        };
        let mut written = self.written.lock().unwrap_or_else(|e| e.into_inner());
        match *written {
            Some(last) if last < seq => {}
            Some(_) => return Ok(()),
            None => anyhow::bail!(
                "Saving is paused to protect {}. Copy any queries you need, check the file and reopen Mallard.",
                short_path(path)
            ),
        }
        crate::profile::write_json(path, |writer| serde_json::to_writer_pretty(writer, saved))
            .with_context(|| path.display().to_string())?;
        *written = Some(seq);
        Ok(())
    }
}

fn lock_profile(dir: &Path) -> std::io::Result<fs::File> {
    fs::create_dir_all(dir)?;
    let file = fs::File::options()
        .create(true)
        .append(true)
        .open(dir.join("profile.lock"))?;
    file.try_lock()?;
    Ok(file)
}

fn migrate_servers(saved: &mut Value) {
    let Some(saved) = saved.as_object_mut() else {
        return;
    };
    let lake = |url: Value| -> Value { Map::from_iter([("lake".to_owned(), url)]).into() };
    if let Some(Value::Array(servers)) = saved.remove("servers") {
        saved
            .entry("sources")
            .or_insert_with(|| servers.into_iter().map(lake).collect());
    }
    if let Some(server) = saved.remove("server").filter(Value::is_string) {
        saved.entry("source").or_insert_with(|| lake(server));
    }
}

fn migrate_state(data: &Path, destination: &Path) -> std::io::Result<()> {
    let old_dir = data.join("analytics-explorer");
    let old = old_dir.join("state.json");
    if destination.try_exists()? || !old.try_exists()? {
        return Ok(());
    }
    match fs::rename(&old, destination) {
        Ok(()) => {
            let _ = fs::remove_dir(old_dir);
            Ok(())
        }
        Err(e) if e.kind() == ErrorKind::NotFound && destination.try_exists()? => Ok(()),
        Err(e) => Err(e),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn session_saves_leave_other_files_alone_and_keep_queries_private() {
        use std::os::unix::fs::{PermissionsExt, symlink};
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("state.json");
        let unrelated = dir.path().join("other");
        fs::write(&unrelated, "unchanged").unwrap();
        symlink(&unrelated, path.with_extension("json.tmp")).unwrap();
        let store = Store::at(&path);
        store.save(1, &Saved::default()).unwrap();
        assert_eq!(fs::read_to_string(unrelated).unwrap(), "unchanged");
        assert!(!path.is_symlink());
        assert_eq!(fs::metadata(&path).unwrap().permissions().mode() & 0o077, 0);
        assert_eq!(store.restore(), (Saved::default(), None));
    }

    #[test]
    fn a_failed_save_can_retry_the_same_revision_without_leaving_a_partial_file() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("state.json");
        fs::create_dir(&path).unwrap();
        let store = Store::at(&path);
        assert!(store.save(1, &Saved::default()).is_err());
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 1);
        fs::remove_dir(&path).unwrap();
        store.save(1, &Saved::default()).unwrap();
        assert!(path.is_file());
    }

    #[test]
    fn a_second_app_cannot_overwrite_the_open_session_or_notebook() {
        let data = tempfile::tempdir().unwrap();
        let store = Store::in_data_dir(data.path());
        let original = Saved {
            appearance: Some(Appearance::Dark),
            ..Saved::default()
        };
        store.save(1, &original).unwrap();
        let second = Store::in_data_dir(data.path());
        assert!(second.save(1, &Saved::default()).is_err());
        assert!(second.journal_path().is_none());
        assert!(second.restore().1.is_some());
        drop(store);
        assert_eq!(Store::in_data_dir(data.path()).restore(), (original, None));
    }

    #[test]
    fn first_launch_moves_the_old_session_intact() {
        let data = tempfile::tempdir().unwrap();
        let old_dir = data.path().join("analytics-explorer");
        let new_dir = data.path().join("mallard");
        fs::create_dir(&old_dir).unwrap();
        fs::create_dir(&new_dir).unwrap();
        let original = include_bytes!("../../tests/fixtures/saved-session.json");
        fs::write(old_dir.join("state.json"), original).unwrap();

        let store = Store::in_data_dir(data.path());
        let restored = store.restore().0;
        assert_eq!(restored.tabs[1].sql, "SELECT 42");
        assert_eq!(fs::read(new_dir.join("state.json")).unwrap(), original);
        assert!(!old_dir.exists());

        store.save(1, &Saved::default()).unwrap();
        drop(store);
        fs::create_dir(&old_dir).unwrap();
        fs::write(old_dir.join("state.json"), original).unwrap();
        assert_eq!(
            Store::in_data_dir(data.path()).restore().0,
            Saved::default()
        );
    }

    #[test]
    fn a_failed_move_can_be_retried_after_the_destination_is_repaired() {
        let data = tempfile::tempdir().unwrap();
        let old_dir = data.path().join("analytics-explorer");
        let new_dir = data.path().join("mallard");
        fs::create_dir(&old_dir).unwrap();
        let original = include_bytes!("../../tests/fixtures/saved-session.json");
        fs::write(old_dir.join("state.json"), original).unwrap();
        fs::write(&new_dir, b"blocking file").unwrap();

        let failed = Store::in_data_dir(data.path());
        fs::remove_file(&new_dir).unwrap();
        assert!(failed.save(1, &Saved::default()).is_err());
        assert!(!new_dir.exists());
        assert_eq!(fs::read(old_dir.join("state.json")).unwrap(), original);

        let restored = Store::in_data_dir(data.path()).restore().0;
        assert_eq!(restored.tabs.len(), 2);
        assert_eq!(fs::read(new_dir.join("state.json")).unwrap(), original);
    }

    #[test]
    fn state_survives_a_round_trip_and_a_bad_file_is_set_aside() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::at(dir.path().join("nested").join("state.json"));
        assert_eq!(store.restore().0, Saved::default());
        let saved = Saved {
            agent: AgentChoice::Bill {
                account: crate::sources::accounts::Kind::FoundryToken,
                model: "claude-sonnet-5-5".into(),
            },
            accounts: vec![Account::AnthropicApiKey],
            appearance: Some(Appearance::Dark),
            tabs: vec![SavedTab {
                path: None,
                title: "Query 1".into(),
                sql: "SELECT 1".into(),
                source: Some(Location::new("duckDbFile", "/data/shop.duckdb")),
            }],
            active: 0,
            history: vec![Ran {
                sql: "SELECT 1".into(),
                params: Vec::new(),
                at: 1_765_000_000,
                took_ms: 12,
                outcome: RanOutcome::Rows {
                    rows: 1,
                    truncated: false,
                },
            }],
            sources: vec![
                Location::new("lake", "http://127.0.0.1:8480"),
                Location::new("somethingNew", "kept as written"),
                Location::new("duckDbFile", "/data/shop.duckdb"),
            ],
            source: Some(Location::new("duckDbFile", "/data/shop.duckdb")),
        };
        store.save(2, &saved).unwrap();
        assert_eq!(store.restore().0, saved);

        store.save(1, &Saved::default()).unwrap();
        assert_eq!(store.restore().0, saved);

        let path = dir.path().join("nested").join("state.json");
        std::fs::write(&path, r#"{"tabs":[],"active":0,"history":[]}"#).unwrap();
        assert_eq!(store.restore().0, Saved::default());

        std::fs::write(&path, b"{ not json").unwrap();
        assert!(store.restore().1.unwrap().contains("for recovery"));
        let backup = path.with_extension("json.unreadable");
        assert_eq!(std::fs::read(&backup).unwrap(), b"{ not json");
        std::fs::write(&path, [0xff, 0xfe, 0x00]).unwrap();
        assert!(store.restore().1.unwrap().contains("Saving is paused"));
        assert!(store.save(3, &saved).is_err());
        assert_eq!(std::fs::read(&backup).unwrap(), b"{ not json");
        assert_eq!(std::fs::read(&path).unwrap(), [0xff, 0xfe, 0x00]);
    }

    #[test]
    fn saved_servers_reopen_as_lake_sources() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("state.json");
        fs::write(
            &path,
            include_bytes!("../../tests/fixtures/saved-session.json"),
        )
        .unwrap();
        let store = Store::at(&path);
        let (saved, issue) = store.restore();
        assert_eq!(issue, None);
        let lake = |url: &str| Location::new("lake", url);
        assert_eq!(
            saved.sources,
            [lake("http://localhost:8480"), lake("http://localhost:8481")]
        );
        assert_eq!(saved.source, Some(lake("http://localhost:8481")));
        assert_eq!(saved.tabs[0].source, None);
        store.save(1, &saved).unwrap();
        let written: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
        assert_eq!(
            written["source"],
            serde_json::json!({"lake": "http://localhost:8481"})
        );
        assert!(written.get("servers").is_none());
        assert_eq!(store.restore().0, saved);
    }

    #[test]
    fn earlier_agent_choices_reopen_on_the_same_agent() {
        use crate::sources::accounts::Kind;
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("state.json");
        for (stored, agent) in [
            (r#""gemini""#, AgentChoice::Antigravity),
            (
                r#"{"bill":"claude-opus-5-5"}"#,
                AgentChoice::Bill {
                    account: Kind::AnthropicApiKey,
                    model: "claude-opus-5-5".into(),
                },
            ),
            (
                r#"{"billFoundry":"claude-sonnet-5-5"}"#,
                AgentChoice::Bill {
                    account: Kind::FoundryToken,
                    model: "claude-sonnet-5-5".into(),
                },
            ),
        ] {
            std::fs::write(
                &path,
                format!(
                    r#"{{"tabs":[{{"title":"Query 1","sql":"SELECT 1"}}],"active":0,"history":[],"agent":{stored}}}"#
                ),
            )
            .unwrap();
            let (saved, issue) = Store::at(&path).restore();
            assert_eq!(issue, None);
            assert_eq!(saved.agent, agent);
            assert_eq!(saved.tabs[0].sql, "SELECT 1");
        }
    }

    #[test]
    fn legacy_credentials_are_bound_to_the_saved_account_only() {
        use crate::sources::keychain;
        keychain::use_memory_for_tests();
        keychain::set("foundry-token", "test", "synthetic").unwrap();
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("state.json");
        let store = Store::at(&path);
        fs::write(&path, r#"{
            "accounts":[
                {"name":"foundry-token","kind":"foundryToken","baseUrl":"https://one.example"},
                {"name":"anthropic-api-key","kind":"anthropicApiKey","baseUrl":"https://other.example"}
            ],
            "sources":[{"foundry":"https://other.example"}]
        }"#).unwrap();
        let (saved, issue) = store.restore();
        assert_eq!(issue, None);
        assert!(keychain::get("foundry-token").unwrap().is_none());
        for stack in [saved.sources[0].address(), "https://one.example:444"] {
            let account = Account::FoundryToken {
                stack: stack.into(),
            };
            assert!(account.secret().unwrap().is_none());
        }
        assert_eq!(
            saved.accounts[0].secret().unwrap().unwrap().expose(),
            "synthetic"
        );
        assert_eq!(saved.accounts[1], Account::AnthropicApiKey);
        store.save(1, &saved).unwrap();
        let written: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
        assert!(written["accounts"][1].get("baseUrl").is_none());
        assert_eq!(store.restore().0, saved);
    }
}
