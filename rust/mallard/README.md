# Mallard Foundry

Mallard Foundry is a desktop SQL client for macOS and Linux. Browse the datasets and ontology objects your Foundry account can access, query them with Spark SQL, and inspect or copy the results. Bill can run read-only queries and cite them in an answer. The notebook saves those answers and steps locally.

## Build the desktop app

You can copy this directory to an empty folder and build it there. Run the commands below from the folder containing `Cargo.toml`. [Rustup](https://rustup.rs/) selects the pinned toolchain. Cargo fetches public dependencies from crates.io and GitHub. The build needs no Foundry credentials, CLI, Node.js or local ontology.

On macOS, install the Xcode Command Line Tools. On Linux, the [installer](clients/desktop/install.sh) checks for desktop libraries and lists missing packages. Saving tokens on Linux requires `secret-tool` and a Secret Service keyring.

```sh
cargo build --release --locked -p mallard-foundry
```

## Connect to Foundry

```sh
cargo run --release --locked -p mallard-foundry
```

1. Choose **Connect Palantir Foundry** and enter your stack URL and a personal access token. Mallard stores the token in the macOS Keychain or the Linux keyring.
2. Expand **Datasets** or **Ontology**. Choose a table and use **Preview** to inspect its rows. Keep datasets and ontology objects in separate queries.
3. Open **Ask** and ask Bill about a table. Bill sends the question and query results to the model through the same stack. You need access to the stack’s model proxy. Select a citation to inspect the query behind an answer.

The desktop client talks to a real Foundry stack. The web app’s local seed data stays separate. Mallard Foundry shares a local profile with other Mallard builds. Close one before opening another.

Bill defaults to Gemini 4 Neon with extra-high reasoning (`XHIGH`). Choose a provider and model in the Ask panel to switch. Switching starts a new conversation. Model access depends on your Foundry account.

## Try Bill without the desktop

This example uses a simulated Foundry stack and model. It reads four rows, then asks Bill to repeat the query and cite the result. It builds without desktop libraries or credentials.

```sh
cargo run --locked -p mallard-bill --example foundry
```

See [Bill’s integration guide](agent/bill/README.md) to use a live model, query your own dataset or embed Bill in another Rust app.

## Install or package

```sh
./clients/desktop/install.sh
./clients/desktop/package.sh
```

The installer adds **Mallard Foundry** to Applications on macOS or to the Linux desktop menu. Run it with `--uninstall` to remove the app and keep your profile. The packaging command writes a zip on macOS or a tarball on Linux under `target/dist/` for the current machine's architecture. It does not publish a release.

## Check

```sh
cargo fmt --all --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked
```

These checks use synthetic data. With the starter’s Node dependencies installed, `pnpm nx run mallard:check` runs the same commands. The app has no Nx build or test target, so it stays out of the web and ontology workflows.

To check the live desktop, set `FOUNDRY_URL` and `FOUNDRY_TOKEN` in your environment. The test runs `SELECT 42 AS n LIMIT 1` through Foundry SQL and asks Bill to cite the result. It uses Foundry compute and model quota without reading a dataset.

```sh
cargo test --locked -p mallard-foundry --test desktop -- --ignored --exact query_and_ask_bill_through_foundry
```

## Code layout

[The app](apps/mallard-foundry/src/lib.rs) selects the Foundry connector and model provider. [Desktop](clients/desktop/) contains the shared window, editor, Arrow grid, notebook and Foundry connection form. [Sources](sources/foundry/) handles catalog and SQL requests. [Bill](agent/bill/) uses the [agent loop and tools](agent/) and the [Foundry model proxy](models/foundry/). The proxy selects the streaming protocol for each model. Claude uses the [Messages client](models/anthropic/).

This directory adapts Mallard for Foundry and is distributed under the [Apache License 2.0](LICENSE). See the [icon credits](clients/desktop/shell/icon/labs/README.md) for third-party artwork.
