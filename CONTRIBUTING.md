# Contributing

Thank you for helping. Bug reports, ideas, code and better translations are all welcome. Please report security problems [privately](./SECURITY.md).

## Try to break it

No independent security expert has audited y3p yet, so every honest attempt helps, also one that finds nothing. Use invented passwords, and only your own vaults, storage and server: never attack y3p.app, web.y3p.app or anybody else's server.

**As a user:** import, sync, fill, use passkeys, restore from your kit, or pull the plug in the middle of it. Tell us what broke, got lost or confused you.

**As a security expert:** begin with [what y3p promises](https://y3p.app/security), [its known limits](https://y3p.app/guide/limits) and the [specification](./spec/README.md). [SECURITY.md](./SECURITY.md) says what matters most.

**With your AI agent:** clone this repository, open your agent in it, and give it this:

```text
Try to break y3p, the password and 2FA vault in this repository. Read AGENTS.md, SECURITY.md,
spec/README.md, apps/website/security.md and apps/website/guide/limits.md first. Then pick one area,
such as the vault format, merging and sync, the sync server, filling in websites, passkeys, or imports,
and look for a way to:
- read, change or forge a vault without its keys
- lose an entry without a word
- get a secret into the wrong website, a log or a request
- sign in with a passkey without a click in y3p, or on a website that it is not for
- get access at a sync server that somebody shouldn't have

Work only on this computer, with invented data. Never touch y3p.app, web.y3p.app or another server.
Prove each finding with a failing test or exact steps, and try to refute it before you report it.
Leave out what the limits already say. For each finding, write what somebody could do, how to repeat
it, the version or commit, and how sure you are. Send nothing yourself: I decide what to report.
```

Check what it says before you send it. Report security problems [privately](./SECURITY.md), and all else as an [issue](https://github.com/NamesMT/y3p/issues/new/choose).

## Set up

Needs [Node.js](https://nodejs.org/) 26 or newer and [pnpm](https://pnpm.io/).

`packages/core` and `packages/import` compile Rust, so their types, tests and builds also need [rustup](https://rustup.rs/) (the toolchain comes from `rust-toolchain.toml`). The first build also builds `wasm-bindgen`, which takes a minute.

The Rust checks need these too, and Rust 1.88 and 1.89 (`rustup toolchain install 1.88 1.89 --profile minimal`), [cargo-nextest](https://nexte.st/) 0.9.150 or newer and [cargo-deny](https://github.com/EmbarkStudios/cargo-deny). The fuzz targets, which are checked too, need a C++ compiler.

```sh
pnpm install
pnpm run check    # lint, types, tests, build, publint and the Rust checks
pnpm run lint:fix # fixes what ESLint can fix
```

`pnpm run fuzz` runs the fuzz targets, and needs [cargo-fuzz](https://github.com/rust-fuzz/cargo-fuzz) (`cargo install --locked cargo-fuzz@0.13.2`).

The extension is in `apps/extension`. This builds it and writes what people load into Chrome to `apps/extension/packed`:

```sh
pnpm -F @local/extension run pack
```

`pnpm run test:browser` tests it without a window, on Linux. It needs `unzip` and `openssl`, and once `pnpm -F @y3p/core exec playwright install chromium`. The first run also downloads Chrome 157 into `~/.cache/y3p`.

[AGENTS.md](./AGENTS.md) has all commands, the structure and the conventions. [`docs/hand-checks.md`](./docs/hand-checks.md) has what only a person can check. [`docs/template.md`](./docs/template.md) says how to take over changes from the template of this repository.

## Send a change

1. For anything bigger than a small repair, open an issue first, so that no work is wasted.
2. Write commits as [Conventional Commits](https://www.conventionalcommits.org/): `fix(sync): …`.
3. Run `pnpm run check`, and open a pull request.

A change of the vault format starts in [`spec/`](./spec/README.md). From the first release on, vaults and backups that people have must always open. Until then, a change replaces the format.

## Languages

All words of the app are in sheets in [`locals/locales`](./locals/locales/README.md), with one column for each language. [LANGUAGES.md](./locals/locales/LANGUAGES.md) lists the languages, who made them and who checked them.

### Review a language

Some languages have no reviewer yet. If you speak one of them fluently:

1. Read all of its texts, best in the app itself: **Settings → Look → Language**. Correct what is wrong in the sheets.
2. Take the most care with the texts about losing the master password or the recovery kit, about erasing, and about files without encryption. A mistake there can cost somebody all their passwords.
3. Put your GitHub name under **Reviewed by** in LANGUAGES.md, and open a pull request.

### Add a language

**A new language must be reviewed by somebody who speaks it fluently.** Without that, it isn't merged, no matter whether a person or a machine translated it. If you speak it fluently, you can review your own translation.

1. Follow [Another language](./locals/locales/README.md#another-language), and translate every text by [these rules](./locals/locales/README.md#translating).
2. Add a row to LANGUAGES.md: who created it, with the name of the tool if it was a machine, and who reviewed it.
3. Open a pull request. If somebody else is the reviewer, have them say there that they have read all of it.

### Change a text

Whoever changes an English text changes the other languages too, or empties their cells: an empty cell shows English.
