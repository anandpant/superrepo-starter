# SuperRepo Starter

A minimal [Palantir SuperRepo](https://www.palantir.com/docs/foundry/superrepo/overview/) you can clone and run: ontology as code, TypeScript functions and a Next.js todo app in one pnpm + Nx monorepo, deployed to Foundry by GitHub Actions.

It is the tooling [Codestrap](https://codestrap.me) uses to ship production apps on the Palantir ontology, cut down to a todo app. It comes from the talk _Accelerate Delivery with Palantir SuperRepo_.

```text
rust/mallard/             optional Foundry desktop SQL client with Bill
ontology/                 ontology as code + seed data   → @ontology/sdk (generated)
functions/typescript-functions/   a TypeScript function on the same SDK
apps/web/                 Next.js todo app, local or deployed ontology
scripts/                  pnpm install auth, stack setup, CI deploy
.github/workflows/        checks (Nx affected) and ontology deploy
```

## What you get

- **A local ontology loop.** Change `ontology/src/ontology.mts` and the OSDK regenerates in seconds. Seed data reloads, and the editor flags every line that no longer fits the model. No deploy, no waiting.
- **Next.js with the same loop.** Palantir ships a Vite plugin for the local ontology. `apps/web` brings the same bridge to Next.js: discovery, `/api` proxy, CA trust and seed reload. One switch picks the local or the deployed ontology, and the component code is the same in both modes.
- **`pnpm install` that just works.** Outside Foundry, `@foundry/*` and `@palantir/*` need a Foundry token. A preinstall hook wires the Foundry CLI's token into pnpm, so other private registries keep working. See [How install auth works](#how-install-auth-works).
- **One push to production.** GitHub Actions checks only what changed (Nx affected), and a merge to `main` deploys the ontology to Foundry.

## Prerequisites

- [Foundry CLI](https://www.palantir.com/docs/foundry/superrepo/foundry-cli), logged in to your stack
- [pnpm](https://pnpm.io/installation) 11 (it downloads the pinned Node.js on its own)
- macOS or Linux (the token helper is a POSIX script; use WSL on Windows)

## Get started

```bash
foundry login
node scripts/set-foundry-stack.mjs https://<your-stack>.palantirfoundry.com   # once per repo, then commit
pnpm install   # 1st: sets up the token helper and stops on purpose
pnpm install   # 2nd: installs everything
pnpm dev       # local ontology + Next.js on http://localhost:3000
```

`pnpm dev` starts the Foundry status server and the local ontology with seed data, waits until the ontology is up, then starts Next.js against it. Changes stay on your machine.

### Try the loop

1. **Break the model.** Delete `priority` from `Task` in `ontology/src/ontology.mts`. Seconds later `apps/web/src/components/Todos.tsx` shows `Property 'priority' does not exist`, and so do `pnpm typecheck` and CI.
2. **Change the data.** Edit a task in `ontology/seed/001-tasks.mts`. The local ontology re-seeds and the page reloads.

Schema and seed changes reset local data, so keep test data in the seed files.

## Commands

| Command           | What it does                                                         |
| ----------------- | -------------------------------------------------------------------- |
| `pnpm dev`        | App against the local ontology (`nx run web:dev:local`)              |
| `pnpm dev:remote` | App against the deployed ontology, with Foundry sign-in (`web:dev`)  |
| `pnpm typecheck`  | Regenerate the OSDK, then typecheck seed data, functions and the app |
| `pnpm build`      | Static export of the app (`apps/web/out`) and compiled functions     |
| `pnpm test`       | Tests for the repo scripts                                           |
| `pnpm configure`  | Create the Foundry project and Marketplace store (first deploy)      |
| `pnpm bundle`     | Build the signed Marketplace bundle (`build/store.zip`)              |
| `pnpm nx graph`   | See how the projects and targets depend on each other                |

## Deploy

- **Ontology → Foundry.** Do the first deploy from your laptop, then merge to `main` and GitHub Actions deploys. See [docs/deploy.md](docs/deploy.md).
- **App → anywhere.** `pnpm build` writes a static site to `apps/web/out`. Host it on Vercel, a bucket, Kubernetes or Foundry. To use the deployed ontology, create a public OAuth client in Developer Console and fill in `apps/web/.env.local` from [`.env.local.example`](apps/web/.env.local.example). For a hosted build, set `NEXT_PUBLIC_REDIRECT_URL` to `https://<your-host>/auth/callback/` and register that URL on the client too; `next build` bakes the value in.

## How install auth works

pnpm resolves `@foundry/*` and `@palantir/*` from the registry in [`.npmrc`](.npmrc). That registry wants a Foundry token, and tokens expire. The Foundry CLI's own answer is to run every install through it (`foundry install pnpm`), which broke our other private registries.

So [`scripts/ensure-foundry-npmrc.js`](scripts/ensure-foundry-npmrc.js) runs as `pnpm:devPreinstall`:

1. It writes `~/.foundry-superrepo/bin/npm-token-foundry-superrepo`, a script that prints a fresh token with `foundry run-with-auth`. It runs the CLI from the repo pnpm is installing, so one helper serves every SuperRepo on the machine. Run pnpm from inside the checkout: the helper finds the repo from the current folder, so `pnpm -C <repo>` from elsewhere gets a 401. Outside a SuperRepo it returns a dummy token, because pnpm runs every token helper on every install.
2. It registers that script as the registry's `tokenHelper` in `~/.npmrc`. If another tool already set a working helper for that registry, it leaves it alone.
3. It stops the install with a "run it again" message. pnpm does not reload `.npmrc` mid-install ([pnpm discussion #16292](https://github.com/orgs/pnpm/discussions/16292)), so the second `pnpm install` picks the helper up.

From then on it is just `pnpm install`. CI skips the hook and passes tokens explicitly (see [`.github/actions/setup-npm-registry`](.github/actions/setup-npm-registry/action.yml)).

### Why `set-foundry-stack`

The `@foundry/*` and `@palantir/*` packages are not on npmjs.org. Every Foundry stack serves them from its own registry, so the URL has your stack's host in it. That host lives in two committed files: `.npmrc`, and `pnpm-lock.yaml`, which records the full download URL of each Foundry package. The starter cannot know your stack, so both files ship with `YOUR-STACK.palantirfoundry.com`, and `pnpm install` stops until it is replaced.

`node scripts/set-foundry-stack.mjs <url>` replaces the host in both files. Run it once when you create your repo from the starter and commit the result. Teammates on the same stack then just run `pnpm install`.

## Make it yours

- **Product name.** Set `bundle.name`, the artifact id in `bundle.mavenCoordinate` and `apiNamespace` in [`foundry.yml`](foundry.yml) before the first deploy.
- **More apps or packages.** Add them under `apps/` and give them a `project.json` with `implicitDependencies: ["ontology"]`. They then import `@ontology/sdk` like `apps/web` does.

## Query Foundry from the desktop

[Mallard Foundry](rust/mallard/README.md) is a standalone Rust and GPUI app for macOS and Linux. Browse datasets and ontology objects, run SQL, or ask Bill a question and follow the cited queries in your local notebook. The app connects directly to your Foundry stack. Bill uses the stack’s model proxy.

With Rust installed through rustup, run this from the repository root.

```bash
rust/mallard/clients/desktop/install.sh
```

Run `rust/mallard/check.sh` to test the desktop against a simulated stack. You can skip the Foundry CLI, pnpm and ontology setup. To try Bill without a desktop or a Foundry account, run the [four-row example](rust/mallard/README.md#try-bill-without-the-desktop).

## License

The starter uses the [MIT license](LICENSE).

Anand Pant, Founding Partner at Codestrap LLC, contributed [Mallard Foundry](rust/mallard/README.md) under the [Apache License 2.0](rust/mallard/LICENSE).
