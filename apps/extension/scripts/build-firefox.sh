#!/bin/sh
# Builds the extension for Firefox from the source alone, into `apps/extension/dist-firefox`: see `BUILD-FIREFOX.md`.
set -eu
cd "$(dirname "$0")/../../.."

# `pack.mjs` adds it to the source for Mozilla if the build has Google Drive or OneDrive. The ids are no secret.
if [ -f client-ids.env ]; then
  set -a
  . ./client-ids.env
  set +a
fi

pnpm install --frozen-lockfile
pnpm exec turbo run build --force --filter='@local/extension^...'
pnpm -F @local/extension run build:firefox
