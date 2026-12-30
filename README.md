# SuperRepo Starter

A minimal [Palantir SuperRepo](https://www.palantir.com/docs/foundry/superrepo/overview/) you can clone and run: ontology as code and a Next.js todo app in one pnpm + Nx monorepo, deployed to Foundry by GitHub Actions.

It is the tooling [Codestrap](https://codestrap.me) uses to ship production apps on the Palantir ontology, cut down to a todo app. It comes from the talk _Accelerate Delivery with Palantir SuperRepo_.

```text
ontology/                 ontology as code + seed data   → @ontology/sdk (generated)
apps/web/                 Next.js todo app, local or deployed ontology
scripts/ci/               Foundry setup check and ontology deploy
.github/workflows/        checks (Nx affected) and ontology deploy
```

## What you get

- **A local ontology loop.** Change `ontology/src/ontology.mts` and the OSDK regenerates in seconds. Seed data reloads, and the editor flags every line that no longer fits the model. No deploy, no waiting.
- **Next.js with the same loop.** Palantir ships a Vite plugin for the local ontology. `apps/web` brings the same bridge to Next.js: discovery, `/api` proxy, CA trust and seed reload. One switch picks the local or the deployed ontology, and the component code is the same in both modes.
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

1. **Break the model.** Delete `priority` from `Task` in `ontology/src/ontology.mts`. Seconds later `apps/web/src/components/Todos.tsx` shows `Property 'priority' does not exist`, and so do `pnpm typecheck` and CI.
2. **Change the data.** Edit a task in `ontology/seed/001-tasks.mts`. The local ontology re-seeds and the page reloads.

Schema and seed changes reset local data, so keep test data in the seed files.

## Commands

| Command           | What it does                                                        |
| ----------------- | ------------------------------------------------------------------- |
| `pnpm dev`        | App against the local ontology (`nx run web:dev:local`)             |
| `pnpm dev:remote` | App against the deployed ontology, with Foundry sign-in (`web:dev`) |
| `pnpm typecheck`  | Regenerate the OSDK, then typecheck seed data and the app           |
| `pnpm build`      | Static export of the app (`apps/web/out`)                           |
| `pnpm test`       | Every project's `test` target (none yet)                            |
| `pnpm configure`  | Create the Foundry project and Marketplace store (first deploy)     |
| `pnpm bundle`     | Build the signed Marketplace bundle (`build/store.zip`)             |
| `pnpm nx graph`   | See how the projects and targets depend on each other               |

## Deploy

- **Ontology → Foundry.** Do the first deploy from your laptop, then merge to `main` and GitHub Actions deploys. See [docs/deploy.md](docs/deploy.md).
- **App → anywhere.** `pnpm build` writes a static site to `apps/web/out`. Host it on Vercel, a bucket, Kubernetes or Foundry. To use the deployed ontology, create a public OAuth client in Developer Console and fill in `apps/web/.env.local` from [`.env.local.example`](apps/web/.env.local.example). For a hosted build, set `NEXT_PUBLIC_REDIRECT_URL` to `https://<your-host>/auth/callback/` and register that URL on the client too; `next build` bakes the value in.

## Make it yours

- **Product name.** Set `bundle.name`, the artifact id in `bundle.mavenCoordinate` and `apiNamespace` in [`foundry.yml`](foundry.yml) before the first deploy.
- **More apps or packages.** Add them under `apps/` and give them a `project.json` with `implicitDependencies: ["ontology"]`. They then import `@ontology/sdk` like `apps/web` does.

## License

[MIT](LICENSE)
