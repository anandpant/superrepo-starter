# Deploy the ontology

The ontology in `ontology/src/ontology.mts` ships to Foundry as a signed Marketplace bundle. Do the first deploy from your laptop. After that, a merge to `main` deploys from GitHub Actions.

Run every command from the repository root.

## First deploy, from a laptop

### 1. Check the stack

```bash
foundry config list
```

`foundry_host` must be the stack you mean. If it isn't, run `foundry login`.

### 2. Name the product

In [`foundry.yml`](../foundry.yml), set `bundle.name` and the artifact id after the colon in `bundle.mavenCoordinate` to the same product name. Set `apiNamespace` to your namespace. Do this before `foundry register`, because the signing certificate is bound to the product name.

### 3. Create the project and Marketplace store

```bash
pnpm configure
```

Pick the organization and create a new project. When it offers optional inputs, choose **Done — skip remaining optional inputs**. This writes `env.yml`.

If `env.yml` has `REPLACE_ME` values (for example group ids for restricted actions), fill them in. `foundry deploy` stops before installing while any `REPLACE_ME` is left.

### 4. Register the signing key

```bash
foundry register
```

Certificates go to `.security/certs/` and the private key stays outside the repo. Do not commit the `signingKeys` entry that this adds to `foundry.yml`. `Certificate Maven product mismatch` means you changed the product name after registering, so register again.

### 5. Build and deploy

Pick a version that was never uploaded for this product:

```bash
FOUNDRY_PRODUCT_VERSION=1.0.0 pnpm bundle
foundry deploy configure
foundry deploy
```

`foundry deploy configure` can write `REPLACE_ME` back into `env.yml`. Check it before `foundry deploy`.

Wait for the installation to finish; an upload alone is not an install. `env.yml` then has an `installation_rid`. **Commit `env.yml`**: its `installation_rid` makes every later deploy, including CI, upgrade this installation instead of creating a new one.

### 6. Verify

Open Ontology Manager and search for your `apiNamespace`. The `Task` object type and both actions should be there. The ontology RID (`ri.ontology.main.ontology.…`) is on the ontology configuration page, and the app needs it in `NEXT_PUBLIC_ONTOLOGY_RID`.

## Deploys from GitHub Actions

[`deploy-ontology.yml`](../.github/workflows/deploy-ontology.yml) runs on every push to `main` that touches `ontology/src/`, `ontology/package.json`, `foundry.yml` or `env.yml`. You can also start it by hand under **Actions → deploy-ontology**, optionally with a version.

Setup, once per repository. Until it's done, both workflows fail at **Check Foundry setup** with what's missing:

1. Repository variable `FOUNDRY_URL`, for example `https://acme.palantirfoundry.com`, with no trailing slash (**Settings → Secrets and variables → Actions → Variables**).
2. Repository secret `FOUNDRY_TOKEN`: a Foundry token. `checks.yml` downloads the Foundry CLI and generates the OSDK with it. GitHub doesn't pass secrets to pull requests from forks or Dependabot, so `checks` fails on those.
3. Environment `foundry` with the secret `FOUNDRY_DEPLOY_TOKEN`: a Foundry token with DevOps publishing permission on the store and project. Add required reviewers to the environment if you want a human to approve each deploy. The job only runs on `main`, also when started by hand.

The job ([`scripts/ci/deploy-ontology.sh`](../scripts/ci/deploy-ontology.sh)) installs the Foundry CLI and registers a runner-local signing key. It then builds the bundle with the next patch version and runs `foundry deploy`. Until `env.yml` is committed, it skips with a warning.

## Versions

Marketplace versions are immutable: a store rejects a version it already has (`Product version already uploaded`). With no version given, CI reads the installed version and adds one patch. If an upload succeeded but its install failed, the installed version trails the newest upload. In that case, run the workflow by hand with a higher version.

## Remove a deployment

The CLI has no uninstall. In Marketplace, uninstall the product named by `bundle.name`. Then search Ontology Manager for the `apiNamespace` and delete anything still listed. Trash the project `pnpm configure` created once you have confirmed that you own it. Uploaded versions stay in the store.
