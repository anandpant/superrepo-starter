#!/usr/bin/env bash
# Fails early, with what to do, when a repo made from the starter isn't
# connected to a Foundry stack yet. Usage: check-foundry-setup.sh SECRET_ENV...
set -euo pipefail

errors=()
[ -n "${FOUNDRY_URL:-}" ] || errors+=("Set the repository variable FOUNDRY_URL, e.g. https://acme.palantirfoundry.com.")
for name in "$@"; do
  [ -n "${!name:-}" ] || errors+=("Set the secret $name.")
done

if [ "${#errors[@]}" -gt 0 ]; then
  for error in "${errors[@]}"; do echo "::error::$error"; done
  echo "::error::This repo is not connected to Foundry yet. See docs/deploy.md."
  exit 1
fi
