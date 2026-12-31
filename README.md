# SuperRepo Starter

A minimal [Palantir SuperRepo](https://www.palantir.com/docs/foundry/superrepo/overview/) you can clone and run: ontology as code and a Next.js todo app in one pnpm + Nx monorepo, deployed to Foundry by GitHub Actions.

It is the tooling [Codestrap](https://codestrap.me) uses to ship production apps on the Palantir ontology, cut down to a todo app. It comes from the talk _Accelerate Delivery with Palantir SuperRepo_.

You can [build Mallard Foundry with Bill](#build-mallard-foundry) without setting up the web app or ontology.

```text
rust/mallard/             optional Foundry desktop SQL client with Bill
ontology/                 ontology as code + seed data   → @ontology/sdk (generated)
apps/web/                 Next.js todo app, local or deployed ontology
scripts/ci/               Foundry setup check and ontology deploy
.github/workflows/        checks (Nx affected) and ontology deploy
```

## What you get

- **A local ontology loop.** Change `ontology/src/ontology.mts` and the OSDK regenerates in seconds. Seed data reloads, and the editor flags every line that no longer fits the model. No deploy, no waiting.
- **Task API.** The browser uses TanStack Query to call Next.js routes. Each route creates a task DAO with the caller’s ontology client. The list, create and complete delegates handle the ontology calls. The list refreshes after writes and every 15 seconds while the tab is visible.
- **One push to production.** GitHub Actions checks only what changed (Nx affected), and a merge to `main` deploys the ontology to Foundry.

## Prerequisites

- [Foundry CLI](https://www.palantir.com/docs/foundry/superrepo/foundry-cli), logged in to your stack
- [pnpm](https://pnpm.io/installation) 11 (it downloads the pinned Node.js on its own)
- macOS or Linux (use WSL on Windows)

## Get started

```bash
foundry login
pnpm install
pnpm dev       # local ontology + Next.js on http://localhost:3000
```

`pnpm dev` starts the Foundry status server and the local ontology with seed data, waits until the ontology is up, then starts Next.js against it. Changes stay on your machine.

### Try the loop

1. **Break the model.** Delete `priority` from `Task` in `ontology/src/ontology.mts`. Seconds later `apps/web/src/server/tasks/delegates/list-tasks.ts` shows `Property 'priority' does not exist`, and so do `pnpm typecheck` and CI.
2. **Change the data.** Edit a task in `ontology/seed/001-tasks.mts`. The local ontology re-seeds and the page reloads.

Schema and seed changes reset local data, so keep test data in the seed files.

## Commands

| Command           | What it does                                                        |
| ----------------- | ------------------------------------------------------------------- |
| `pnpm dev`        | App against the local ontology (`nx run web:dev:local`)             |
| `pnpm dev:remote` | App against the deployed ontology, with Foundry sign-in (`web:dev`) |
| `pnpm typecheck`  | Regenerate the OSDK, then typecheck seed data and the app           |
| `pnpm build`      | Build the Next.js app and API routes                                |
| `pnpm test`       | Run the task API tests against a fresh local ontology               |
| `pnpm configure`  | Create the Foundry project and Marketplace store (first deploy)     |
| `pnpm bundle`     | Build the signed Marketplace bundle (`build/store.zip`)             |
| `pnpm nx graph`   | See how the projects and targets depend on each other               |

Stop `pnpm dev` before running `pnpm test`. Both commands start the local ontology in this checkout. The tests use test tokens and write only to the local ontology.

## Deploy

- **Ontology → Foundry.** Do the first deploy from your laptop, then merge to `main` and GitHub Actions deploys. See [docs/deploy.md](docs/deploy.md).
- **App → Next.js server.** Create a public OAuth client in Developer Console and fill in `apps/web/.env.local` from [the example](apps/web/.env.local.example). Register `https://<your-host>/auth/callback/` and set `NEXT_PUBLIC_REDIRECT_URL` to that URL before building. Run `pnpm build` followed by `pnpm --dir apps/web exec next start`, or deploy to a host that runs Next.js routes. Static hosting alone cannot serve the task API.

## Make it yours

- **Product name.** Set `bundle.name`, the artifact id in `bundle.mavenCoordinate` and `apiNamespace` in [`foundry.yml`](foundry.yml) before the first deploy.
- **More apps or packages.** Add them under `apps/` and give them a `project.json` with `implicitDependencies: ["ontology"]`. They then import `@ontology/sdk` like `apps/web` does.

## Build Mallard Foundry

[Mallard Foundry](rust/mallard/README.md) is a desktop app for browsing Foundry data, running SQL and asking Bill questions. The build requires [rustup](https://rustup.rs/) and [platform dependencies](rust/mallard/README.md#build-the-desktop-app). You can skip pnpm, the Foundry CLI and stack credentials.

To build a release without installing it, run this from the repository root.

```bash
rust/mallard/clients/desktop/package.sh
```

The archive in `rust/mallard/target/dist/` matches your OS and CPU architecture.

- **macOS** — Unzip the archive and drag **Mallard Foundry.app** to Applications.
- **Linux** — Extract the `.tar.gz` and run `./install.sh` inside the extracted folder.

To build and install directly, run `rust/mallard/clients/desktop/install.sh` instead. See how to [connect to Foundry](rust/mallard/README.md#connect-to-foundry), [test against a simulated stack](rust/mallard/README.md#check) or [try Bill without an account](rust/mallard/README.md#try-bill-without-the-desktop).

## License

The starter uses the [MIT license](LICENSE). Mallard Foundry uses [Apache 2.0](rust/mallard/LICENSE).
