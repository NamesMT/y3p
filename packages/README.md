# Packages

Packages for npm. One with `"private": true` in its `package.json` is never published. Each has its own changelog and release. For now, they get the same version number as the apps.

[tsdown](https://tsdown.dev/) builds them, [publint](https://publint.dev/) then checks what would be published, and [Vitest](https://vitest.dev/) tests behaviour and types.

| Package | What it is |
|---|---|
| [`@y3p/core`](./core/README.md) | The vault core for JavaScript |
| [`@y3p/import`](./import/README.md) | Reads QR codes, setup links and other apps' backups |

## Add a package

1. Give its directory a `package.json` with `name`, `description`, `license`, `repository.directory`, `version` `0.0.0`, `exports` naming files in `dist`, and the `build`, `lint`, `test` and `test:types` scripts. Extend `@local/tsconfig`.
2. Add `tsdown`, `vitest` and anything else it needs to the catalog in `pnpm-workspace.yaml`, and depend on them with `"catalog:"`.
3. Run `pnpm install`.

Another package here uses it with `"<name>": "workspace:*"` in its dependencies. That resolves to `dist`, so build the library first, or point `paths` in `tsconfig.json` at its source and bundle it.

`pnpm -F <name> build` and `pnpm -F <name> test` run one package's tasks.

## Release the apps

**Actions → Release the apps → Run workflow** ([`release-apps.yml`](../.github/workflows/release-apps.yml)) runs the checks and makes a draft release `v<version>` with the extension, the web app, the server for Linux, their SHA-256 sums and a [signed build record](../docs/verify.md). If the checks passed on the same commit, turn **checks** off. The version is in `apps/extension/package.json` and must be that of the server too. Look at the draft, then publish it: that also puts the server on GitHub’s registry, as `ghcr.io/namesmt/y3p-server` ([`release-image.yml`](../.github/workflows/release-image.yml)). GitHub makes a new image private: after the first time, change that in the settings of the package, and try `docker pull` without being signed in. The packages below and the Chrome Web Store are separate steps.

Before that, keep what this version writes, so that every later one is tested with it. On the commit of the release:

```sh
pnpm exec turbo run build:test --filter=@local/extension
Y3P_RELEASED=<version> pnpm -F @local/extension exec vitest run --project browser released
```

Commit the new file in `apps/extension/test/released`, and never change it again.

## Release a package

Releases run from **Actions → Release → Run workflow** ([`release.yml`](../.github/workflows/release.yml)), one package per run, or from a terminal:

```sh
gh workflow run release.yml -f package=@y3p/core -f version=<version> -f dry-run=true
```

The workflow runs the checks on several computers, and then [`repo-release`](https://github.com/NamesMT/repo-release) writes the package's `CHANGELOG.md`, bumps its version, commits, tags `<package>@<version>`, pushes, creates the GitHub release and publishes to npm. A push to `main` publishes nothing.

When you release several packages in a row, turn **checks** off (`-f checks=false`) for all but the first: the workflow then only builds the package.

Leave the version empty to bump it from the commits, or give a higher one without a leading `v`. **dry-run** prints the changelog and every step, and changes nothing. `pnpm run release:check <package> [version]` checks a version beforehand. A package with `"private": true` gets a changelog, tag and GitHub release, but is never published. Release a package before the ones that depend on it. Start the next release only when the one before it is done: a release publishes nothing if `main` has moved since it was started.

### The first time

npm can trust this workflow, so no token is stored. It may want the package to exist first, so publish the first version yourself:

1. Try **dry-run** with the version.
2. Run the workflow with that version and **publish** unchecked. Then check out the new tag, and run `pnpm install` and `pnpm exec turbo run build --filter=<package>`.
3. In the package's directory, run `pnpm publish --access public --no-git-checks` once, after `npm login`.
4. Set your GitHub owner, repository and `release.yml` as the trusted publisher: `npx npm@latest trust github <package> --file release.yml --repo <owner>/<repository> --allow-publish`, or in the [package's settings](https://docs.npmjs.com/trusted-publishers/).

From then on, run the workflow with **publish** checked. A version can never be replaced on npm.

### If only the npm upload failed

Look on npm for the version and for pending approvals first; indexing takes a while. Then run the workflow for the same package and its current version, with **publish**, **publish-only** and **dry-run** checked. Uncheck **dry-run** to upload. Prereleases use the `next` tag.

The retry needs the GitHub release, its tag and an unpublished version, and refuses if any file other than `release.yml` changed since that tag.
