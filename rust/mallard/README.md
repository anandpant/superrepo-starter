# Mallard Foundry

Mallard Foundry is a native SQL client for macOS and Linux built with Rust and GPUI Kit. Browse the datasets and ontology objects your Foundry account can access, query them with Spark SQL, and inspect or copy the results. Bill can run read-only queries and cite them in an answer. The notebook saves those answers and steps locally.

## Build the desktop app

Run these commands in `rust/mallard`, or copy this directory to an empty folder and build there. [Rustup](https://rustup.rs/) selects Rust 1.100. Cargo fetches public dependencies from crates.io and GitHub. You can build and test without Node.js, the Foundry CLI, credentials or a local ontology.

- **macOS** — Install the Xcode Command Line Tools with `xcode-select --install`.
- **Linux** — Install a C/C++ toolchain, pkg-config and development libraries for XCB, xkbcommon, xkbcommon-x11, Wayland and Vulkan. The [source installer](clients/desktop/install.sh) lists missing packages for apt, dnf and pacman. To run the app, use X11 or Wayland with a working Vulkan driver. Saving tokens requires `secret-tool` and a Secret Service keyring.

If the window opens black with Mesa software rendering, update the Vulkan driver. On Debian 12, the same app showed a black window with Mesa 22.3.6 and rendered correctly with Mesa 25.0.7 from backports.

```sh
cargo build --release --locked -p mallard-foundry
```

## Connect to Foundry

```sh
cargo run --release --locked -p mallard-foundry
```

1. Enter your stack’s HTTPS URL and a personal access token in the Foundry connection form. Mallard stores the token in the macOS Keychain or the Linux keyring.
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

From `rust/mallard`, choose one command. Each builds the release binary from source.

| Command                                      | Result                                                                                                       |
| -------------------------------------------- | ------------------------------------------------------------------------------------------------------------ |
| `./clients/desktop/install.sh`               | Installs **Mallard Foundry** in Applications on macOS or in the Linux desktop menu.                          |
| `./clients/desktop/package.sh`               | Creates a macOS `.zip` or Linux `.tar.gz` in `target/dist/` for the build machine’s OS and CPU architecture. |
| `./clients/desktop/install.sh --bundle-only` | Creates `target/release/Mallard Foundry.app` on macOS without installing or archiving it.                    |

To install from an archive, extract it on a matching machine. On macOS, drag **Mallard Foundry.app** to Applications. The app has an ad hoc signature and is not notarized. On Linux, run `./install.sh` in the extracted folder. It uses the included binary. Neither archive requires Rust to run.

Run the installer with `--uninstall` to remove the app and keep your profile. Packaging does not publish a release.

## Check

```sh
./check.sh
```

This runs rustfmt, Clippy, the workspace tests and the four-row Bill example. The desktop tests open a GPUI test window against a simulated stack.

In the starter, Nx treats the Cargo workspace as one project, `mallard`. A change to Bill, the desktop, a shared crate or `Cargo.lock` selects `mallard:check`. Markdown edits skip the check. The web and ontology workflows use separate targets.

From the repository root with Node dependencies installed, use Nx 24 to see affected projects, explain task selection or run the check.

```sh
pnpm nx graph --affected
pnpm nx affected -t check typecheck test build --explain
pnpm nx affected -t check
```

To run `./check.sh` regardless of what changed, use `pnpm nx run mallard:check`.

To check the live desktop, set `FOUNDRY_URL` and `FOUNDRY_TOKEN` in your environment. The test runs `SELECT 42 AS n LIMIT 1` through Foundry SQL and asks Bill to cite the result. It uses Foundry compute and model quota without reading a dataset.

```sh
cargo test --locked -p mallard-foundry --test desktop -- --ignored --exact query_and_ask_bill_through_foundry
```

## Code layout

| Where to start                                         | What it does                                                                                          |
| ------------------------------------------------------ | ----------------------------------------------------------------------------------------------------- |
| [Desktop entry point](apps/mallard-foundry/src/lib.rs) | Connects the [GPUI shell](clients/desktop/shell/) to the [Foundry adapter](clients/desktop/foundry/). |
| [Foundry data client](sources/foundry/)                | Browses datasets and ontology objects, runs SQL and returns Arrow batches.                            |
| [Bill](agent/bill/)                                    | Uses the [agent loop](agent/loop/) and [tools](agent/tools/) to answer questions and cite queries.    |
| [Model clients](models/foundry/)                       | Routes requests through the stack’s model proxy using the selected model’s streaming protocol.        |
| [Shared interfaces](contracts/)                        | Defines the data, authentication and tool types the libraries exchange.                               |

The data client, model clients and Bill can run without GPUI. The [standalone example](agent/bill/examples/foundry.rs) shows how to use them together.

## License

[Copyright 2026 Anand Pant (Founding Partner at Codestrap LLC)](apps/mallard-foundry/NOTICE)

Mallard Foundry is distributed under the [Apache License 2.0](LICENSE). See the [icon credits](clients/desktop/shell/icon/labs/README.md) for third-party artwork.
