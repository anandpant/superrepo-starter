use std::{path::Path, rc::Rc, sync::Arc};

use anyhow::Result;
use arrow_array::RecordBatch;
use arrow_schema::{Schema, SchemaRef};
use async_channel::Receiver;
use gpui_kit::{
    AnyElement, AnyView, App, Context, FocusHandle, Global, Hsla, Subscription, Window,
};
use mallard_agent_loop::{ModelRef, Secret};
use mallard_source::{Location, SourceRef};

use crate::{
    app::{Command, MallardWindow},
    art::lab::Lab,
    ask::{
        agents::{AgentChoice, Readiness},
        bill_agent::BillAsk,
        conversation::{Host, Update},
    },
    notebook::query_graph::Reads,
    notebook::replay::Replay,
    sources::accounts::{Account, Kind},
    workbench::{catalog::Catalog, check::Outcome, completion::Words},
};

pub struct Composition {
    pub app_id: &'static str,
    pub connectors: Vec<Rc<dyn Connector>>,
    pub models: Vec<Rc<dyn ModelProvider>>,
    pub features: Vec<Rc<dyn Feature>>,
    pub agents: Option<Arc<dyn ExternalAgents>>,
    pub engine: Option<Arc<dyn ResultEngine>>,
    pub sql: Option<Arc<dyn SqlTools>>,
}

impl Global for Composition {}

impl Composition {
    pub fn connector(&self, kind: &str) -> Option<&Rc<dyn Connector>> {
        self.connectors.iter().find(|c| c.kind() == kind)
    }

    pub fn cache_hint(&self, location: &Location, sql: &str) -> Option<String> {
        self.connector(location.kind())?.cache_hint(sql)
    }

    pub fn knows(&self, location: &Location) -> bool {
        self.connector(location.kind()).is_some()
    }

    pub fn name(&self, location: &Location) -> String {
        match self.connector(location.kind()) {
            Some(connector) => connector.name(location.address()),
            None => location.address().to_owned(),
        }
    }

    pub fn model(&self, kind: Kind) -> Option<&Rc<dyn ModelProvider>> {
        self.models.iter().find(|m| m.kind() == kind)
    }

    pub(crate) fn account(&self, location: &Location) -> Option<Account> {
        self.connector(location.kind())?.account(location.address())
    }

    pub(crate) fn save_key(
        &self,
        account: &Account,
        value: String,
        connection: Option<&Location>,
    ) -> impl Future<Output = Result<(Secret, Option<SourceRef>)>> + Send + 'static {
        let secret = Secret::new(value.trim());
        let source = connection.and_then(|location| {
            self.connector(location.kind())
                .map(|connector| connector.open(location.address(), Some(&secret)))
        });
        let account = account.clone();
        crate::runtime::enter(async move {
            let source = source.transpose()?;
            if let Some(source) = &source {
                source.check().await?;
            }
            let saved = account.store(secret.expose())?;
            Ok((saved, source))
        })
    }

    pub fn open(&self, location: &Location) -> Result<SourceRef, String> {
        let connector = self.connector(location.kind()).ok_or_else(|| {
            format!(
                "This build of Mallard can’t open {} sources.",
                location.kind()
            )
        })?;
        let secret = match connector.account(location.address()) {
            Some(account) => Some(
                account
                    .secret()
                    .map_err(|e| format!("{e:#}"))?
                    .ok_or_else(|| connector.missing_secret().to_owned())?,
            ),
            None => None,
        };
        connector
            .open(location.address(), secret.as_ref())
            .map_err(|e| format!("{e:#}"))
    }
}

impl Composition {
    pub(crate) fn definitions(&self) -> Vec<crate::app::window::commands::Definition> {
        use crate::app::window::commands::action;
        let pages = self.features.iter().flat_map(|f| f.pages()).map(|page| {
            action(
                Command::ShowPage(crate::app::Page::Feature(page.id)),
                page.palette,
            )
            .short(page.control)
        });
        let commands = self
            .features
            .iter()
            .flat_map(|f| f.commands())
            .map(|command| {
                action(Command::Feature(command.id), command.palette).short(command.control)
            });
        let tables = self
            .features
            .iter()
            .flat_map(|f| f.table_actions())
            .map(|table| {
                action(Command::TableAction(table.id), table.palette).short(table.control)
            });
        let sources = self
            .connectors
            .iter()
            .map(|c| action(Command::AddSource(c.kind()), c.add().menu));
        pages.chain(commands).chain(tables).chain(sources).collect()
    }

    pub fn table_action(&self, id: &str) -> Option<&'static TableAction> {
        self.features
            .iter()
            .flat_map(|f| f.table_actions())
            .find(|action| action.id == id)
    }
}

pub fn composition(cx: &App) -> &Composition {
    cx.global::<Composition>()
}

pub enum AddForm {
    Address {
        title: &'static str,
        placeholder: &'static str,
        field: &'static str,
    },
    File,
    Token {
        title: &'static str,
        field: &'static str,
        account: Kind,
    },
}

pub struct AddAction {
    pub id: &'static str,
    pub first_run: &'static str,
    pub menu: &'static str,
    pub icon: gpui_kit::assets::IconName,
    pub menu_icon: gpui_kit::assets::IconName,
    pub art: Option<Lab>,
}

pub trait Connector: 'static {
    fn kind(&self) -> &'static str;

    fn icon(&self) -> gpui_kit::assets::IconName;

    fn name(&self, address: &str) -> String;

    fn count(&self, n: usize) -> Option<String>;

    fn add(&self) -> AddAction;

    fn form(&self) -> AddForm;

    fn normalize(&self, typed: &str) -> Result<String> {
        Ok(typed.trim().to_owned())
    }

    fn account(&self, address: &str) -> Option<Account> {
        let _ = address;
        None
    }

    fn cache_hint(&self, _sql: &str) -> Option<String> {
        None
    }

    fn missing_secret(&self) -> &'static str {
        "There’s no saved secret for this source."
    }

    fn open(&self, address: &str, secret: Option<&Secret>) -> Result<SourceRef>;

    fn startup(&self) -> Option<String> {
        None
    }
}

#[derive(Clone, Copy)]
pub struct ModelChoice {
    pub id: &'static str,
    pub name: &'static str,
    pub maker: &'static str,
    pub lab: Option<Lab>,
    pub experimental: bool,
}

pub trait ModelProvider: 'static {
    fn kind(&self) -> Kind;

    fn models(&self) -> Vec<ModelChoice>;

    fn account(&self, address: Option<&str>) -> Result<Account>;

    fn connect(&self, account: &Account, secret: Secret, model: &str) -> Result<ModelRef>;
}

pub trait ExternalAgents: Send + Sync + 'static {
    fn choices(&self) -> &'static [AgentChoice];

    fn readiness(&self, choice: &AgentChoice) -> Readiness;

    fn ready(&self) -> bool;

    fn wait(&self);

    fn prepare(&self);

    fn handles(&self, location: &Location) -> bool;

    fn start(
        &self,
        choice: &AgentChoice,
        location: &Location,
        question: String,
    ) -> Result<(Host, Receiver<Update>)>;
}

pub trait ResultEngine: Send + Sync + 'static {
    fn store(&self, schema: &Schema, batches: &[RecordBatch]) -> Result<Arc<dyn StoredResult>>;

    fn close(&self);
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Export {
    Csv,
    Parquet,
}

impl Export {
    pub fn extension(self) -> &'static str {
        match self {
            Export::Csv => "csv",
            Export::Parquet => "parquet",
        }
    }
}

pub trait StoredResult: Send + Sync {
    fn order(&self, col: usize, ascending: bool) -> Result<Vec<u32>>;

    fn summarize(&self, schema: &Schema) -> Result<(SchemaRef, Vec<RecordBatch>)>;

    fn export(
        &self,
        schema: &Schema,
        sorted: Option<(usize, bool)>,
        path: &Path,
        format: Export,
    ) -> Result<()>;
}

pub trait SqlCheck: Send + Sync {
    fn check(&self, sql: &str) -> (Outcome, usize);

    fn parameter_count(&self, sql: &str) -> usize;
}

pub trait SqlTools: Send + Sync + 'static {
    fn checker(&self, catalog: &Arc<Catalog>) -> Result<(Arc<dyn SqlCheck>, Words)>;

    fn reads(&self, sql: &str) -> Reads;
}

#[derive(Clone, Copy)]
pub enum Nav {
    Primary,
    Quiet,
}

pub struct PageSpec {
    pub id: &'static str,
    pub nav: Nav,
    pub palette: &'static str,
    pub control: &'static str,
}

pub struct CommandSpec {
    pub id: &'static str,
    pub palette: &'static str,
    pub control: &'static str,
}

pub struct TableAction {
    pub id: &'static str,
    pub kind: &'static str,
    pub palette: &'static str,
    pub control: &'static str,
    pub icon: gpui_kit::component::IconName,
    pub hint: &'static str,
    pub unavailable: &'static str,
    pub needs_row_counts: bool,
    pub sql: fn(&str, &str) -> String,
}

pub struct HomeTile {
    pub duck: crate::art::duck::Duck,
    pub title: &'static str,
    pub line: crate::home::Line,
    pub page: crate::app::Page,
}

pub struct SavedQuery {
    pub title: &'static str,
    pub sql: &'static str,
}

pub trait Feature: 'static {
    fn pages(&self) -> &'static [PageSpec] {
        &[]
    }

    fn commands(&self) -> &'static [CommandSpec] {
        &[]
    }

    fn saved_queries(&self) -> Vec<SavedQuery> {
        vec![]
    }

    fn table_actions(&self) -> &'static [TableAction] {
        &[]
    }

    fn open(
        &self,
        window: &mut Window,
        cx: &mut Context<MallardWindow>,
    ) -> (Rc<dyn WindowFeature>, Vec<Subscription>);

    fn ask_bill(
        &self,
        location: &Location,
        ask: BillAsk,
    ) -> Result<(Host, Receiver<Update>), BillAsk> {
        let _ = location;
        Err(ask)
    }
}

pub trait WindowFeature: 'static {
    fn page(&self, id: &str) -> Option<AnyView> {
        let _ = id;
        None
    }

    fn page_available(&self, id: &str, cx: &App) -> bool {
        let _ = (id, cx);
        false
    }

    fn page_dot(&self, id: &str, cx: &App) -> Option<Hsla> {
        let _ = (id, cx);
        None
    }

    fn page_focus(&self, id: &str, cx: &App) -> Option<FocusHandle> {
        let _ = (id, cx);
        None
    }

    fn show_page(&self, id: &str, window: &mut Window, cx: &mut App) {
        let _ = (id, window, cx);
    }

    fn hide_page(&self, id: &str, cx: &mut App) {
        let _ = (id, cx);
    }

    fn command_enabled(&self, id: &str, app: &MallardWindow, cx: &App) -> bool {
        let _ = (id, app, cx);
        false
    }

    fn run(
        &self,
        id: &str,
        app: &mut MallardWindow,
        window: &mut Window,
        cx: &mut Context<MallardWindow>,
    ) {
        let _ = (id, app, window, cx);
    }

    fn palette(&self, cx: &App) -> Vec<(String, Command)> {
        let _ = cx;
        vec![]
    }

    fn source_shown(
        &self,
        location: &Location,
        app: &mut MallardWindow,
        cx: &mut Context<MallardWindow>,
    ) {
        let _ = (location, app, cx);
    }

    fn source_removed(
        &self,
        location: &Location,
        app: &mut MallardWindow,
        cx: &mut Context<MallardWindow>,
    ) {
        let _ = (location, app, cx);
    }

    fn refresh(&self, cx: &mut App) {
        let _ = cx;
    }

    fn ran(&self, location: &Location, cx: &mut App) {
        let _ = (location, cx);
    }

    fn home_tiles(&self, cx: &App) -> Vec<HomeTile> {
        let _ = cx;
        vec![]
    }

    fn home_strip(&self, cx: &App) -> Option<AnyElement> {
        let _ = cx;
        None
    }

    fn sidebar_footer(
        &self,
        location: &Location,
        app: &MallardWindow,
        cx: &App,
    ) -> Option<AnyElement> {
        let _ = (location, app, cx);
        None
    }

    fn replay(
        &self,
        location: &Location,
        snapshot: Option<i64>,
        catalog: Option<Arc<Catalog>>,
    ) -> Option<Box<dyn Replay>> {
        let _ = (location, snapshot, catalog);
        None
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::Composition;

    pub(crate) fn empty() -> Composition {
        Composition {
            app_id: "mallard-test",
            connectors: vec![],
            models: vec![],
            features: vec![],
            agents: None,
            engine: None,
            sql: None,
        }
    }
}
