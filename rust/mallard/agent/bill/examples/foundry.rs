#[path = "../test-support/foundry.rs"]
mod demo;

use std::{env, sync::Arc};

use anyhow::{Result, bail, ensure};
use mallard_agent_loop::{CancellationToken, ModelRef, Secret};
use mallard_bill::Bill;
use mallard_source::Query;
use mallard_source_foundry::Foundry;

#[tokio::main(flavor = "current_thread")]
async fn main() -> Result<()> {
    let (source, model, path) = connect()?;
    let table = source.resource(&path).await?;
    ensure!(table.is_table(), "Choose a dataset or table");
    for column in source.columns(&table).await? {
        println!("{}  {}", column.name, column.data_type);
    }
    let sql = format!("SELECT * FROM {} LIMIT 4", table.table());
    let preview = source.query(Query::new(&sql)).await?;
    println!("Preview returned {} rows", preview.rows());

    let mut bill = Bill::new(model, Arc::new(source));
    let question = format!("Run this query exactly once. How many rows did it return? {sql}");
    let answer = bill.ask(question, &CancellationToken::new()).await?;
    ensure!(
        !answer.detail.journey.step_ids.is_empty(),
        "Bill did not cite a read"
    );
    println!("Bill answered “{}”", answer.text);
    Ok(())
}

fn connect() -> Result<(Foundry, ModelRef, String)> {
    let args: Vec<_> = env::args().skip(1).collect();
    let model = env::var("MALLARD_ASK_MODEL").unwrap_or_else(|_| "gemini-4-neon".into());
    let live = || -> Result<_> {
        let url = env::var("FOUNDRY_URL")?;
        ensure!(url.starts_with("https://"), "Use an HTTPS Foundry URL");
        Ok((url, Secret::new(env::var("FOUNDRY_TOKEN")?)))
    };
    let (url, token, source, path) = match args.as_slice() {
        [] => {
            let url = demo::local_stack().0;
            let source = Foundry::new(&url, demo::stack::TOKEN)?;
            (
                url,
                Secret::new(demo::stack::TOKEN),
                source,
                "/Demo/numbers",
            )
        }
        [flag] if flag == "--live-model" => {
            let (url, token) = live()?;
            let source = Foundry::new(&demo::local_stack().0, demo::stack::TOKEN)?;
            (url, token, source, "/Demo/numbers")
        }
        [flag, path] if flag == "--live" => {
            let (url, token) = live()?;
            let source = Foundry::new(&url, token.expose())?;
            (url, token, source, path.as_str())
        }
        _ => bail!("Expected no arguments, --live-model, or --live /Space/Project/dataset"),
    };
    let model = mallard_model_foundry::connect(&url, token, &model)?;
    Ok((source, model, path.to_owned()))
}
