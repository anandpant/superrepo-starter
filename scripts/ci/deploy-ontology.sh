#!/usr/bin/env bash
# Builds the SuperRepo bundle and installs it on Foundry. Run from the repo
# root after CI has configured Foundry CLI auth.
set -euo pipefail

: "${FOUNDRY_URL:?FOUNDRY_URL is required}"
: "${FOUNDRY_CLI_TOKEN_PATH:?FOUNDRY_CLI_TOKEN_PATH is required}"

# The first install happens from a laptop (docs/deploy.md) and commits env.yml.
# Its installation_rid makes every CI run upgrade that same installation.
if [ ! -f env.yml ]; then
  echo "::warning::No env.yml yet. Do the first deploy from a laptop (docs/deploy.md), commit env.yml, then CI takes over."
  exit 0
fi

# Marketplace versions are immutable. Default to the installed version + 1 patch.
VERSION="${FOUNDRY_PRODUCT_VERSION:-}"
rid="$(sed -n 's/^installation_rid: *//p' env.yml)"
if [ -z "$VERSION" ] && [ -n "$rid" ]; then
  VERSION="$(curl -fsS "$FOUNDRY_URL/marketplace/api/block-set-installation/metadata/$rid" \
    -H "Authorization: Bearer $(cat "$FOUNDRY_CLI_TOKEN_PATH")" |
    node -e '
      const { semverVersion: { major, minor, patch } } = JSON.parse(require("fs").readFileSync(0, "utf8"));
      console.log(`${major}.${minor}.${patch + 1}`);
    ')"
fi
echo "Deploying version ${VERSION:-1.0.0}"

# Register before building: the bundle is signed with a runner-local key. A
# committed signingKeys entry points at a key the runner doesn't have.
if grep -q '^signingKeys:' foundry.yml; then
  echo "::error::foundry.yml has a signingKeys entry from a laptop 'foundry register'. Remove it and commit."
  exit 1
fi
foundry register --non-interactive
FOUNDRY_PRODUCT_VERSION="${VERSION:-1.0.0}" pnpm run bundle

job_rid="$(mktemp)"
trap 'rm -f "$job_rid"' EXIT
foundry deploy --non-interactive --job-rid-output "$job_rid"
foundry deploy poll --job-rid "$(cat "$job_rid")" --timeout-secs 1800
