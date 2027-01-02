<div align="center">

<img src="./apps/website/public/icon.svg" width="88" height="88" alt="">

<h1>y3p</h1>

**y**ep, **a**nother **a**uthenticator, **c**ross-**p**latform<br>
Two-factor codes, passwords, passkeys and tokens in one encrypted vault that is really yours.

[**Get started**](https://y3p.app/guide/start) · [Web app](https://web.y3p.app) · [Website](https://y3p.app) · [How it protects you](https://y3p.app/security) · [Specification](./spec/README.md) · [Host the sync server](./crates/y3p-server/README.md)

<a href="https://y3p.app">
<picture>
  <source media="(prefers-color-scheme: dark)" srcset="./.github/readme/hero-dark.webp">
  <img src="./.github/readme/hero-light.webp" width="100%" alt="y3p in a browser tab, as the popup of the extension, and on a phone, all with the same list of accounts">
</picture>
</a>

</div>

y3p keeps your sign-in codes, passwords and passkeys on your own devices, and syncs them through a place that **you** choose: your own server, an S3 bucket, Google Drive or OneDrive. Whoever runs that place can’t read your entries. There is no account, and no company in the middle.

## What you get

- **Quick every day.** Copy with one click, or press <kbd>Alt</kbd>+<kbd>Shift</kbd>+<kbd>F</kbd> to fill in the page you are on.
- **Passkeys for websites.** The extension creates them, keeps them in your vault and signs in with them. It checks related domains and shows reports from websites about changed accounts or passkeys for you to review. [What works, and what doesn’t](https://y3p.app/guide/passkeys).
- **Your storage, your choice.** Four kinds of places work today, and you can move to another one later. Or don't sync at all: y3p works offline.
- **More devices, no fights.** If two of them change the same password, code, token or note, y3p keeps both versions and shows you.
- **An extra lock for what matters most.** Put it on your bank or email, and y3p asks each time before it uses their secrets, even while the vault is open.
- **A way back.** A recovery kit on paper, encrypted backups, earlier versions of each entry, and a trash.
- **Codes and passwords, together or apart.** One vault for everything, or two with different master passwords.
- **Easy to move in, easy to leave.** Bring your codes from Google Authenticator, 2FAS or authenticator.cc, and your passwords from Bitwarden or a CSV file. From Bitwarden, passkeys come too. Export everything whenever you want.
- **No account, no ads, no analytics by default.**
- **Ten languages, three looks,** light and dark, for the keyboard, the mouse, fingers and screen readers.

<p align="center">
<picture>
  <source media="(prefers-color-scheme: dark)" srcset="./.github/readme/tour-dark.webp">
  <img src="./.github/readme/tour-light.webp" width="720" alt="An animated tour: a click copies a code, a shortcut fills in a login, the keyboard alone finds a code, copies it and fills it in, y3p finds a QR code on a page, a new entry appears on a phone, codes move in from other apps, y3p works offline, makes a strong password, and gets everything back from a backup with a normal or a strict recovery kit">
</picture>
</p>

## Get y3p

| | |
|---|---|
| **Chrome extension** | Fill in websites and sign in with passkeys. [Install it from the Chrome Web Store](https://chromewebstore.google.com/detail/y3p-authenticator-officia/jdinbnhdmjdijmhglhphihcplkpapakl) |
| **Firefox extension** | Fill in websites and sign in with passkeys on desktop Firefox 153 or later. [Build and availability](./docs/firefox.md) |
| **Web app (PWA)** | A quick method for all platforms, phone and desktop, works offline. Open [web.y3p.app](https://web.y3p.app) and install it |
| **Sync server** | Optional. One small program with one SQLite database, for you and the people you trust. [Run it](./crates/y3p-server/README.md#install) with home-hosted, Docker or by itself |
| **Desktop and mobile apps** | [Planned](./ROADMAP.md), on the same core |

Every [release](https://github.com/NamesMT/y3p/releases) has the extension, the web app and the server as files. [Check a download](./docs/verify.md) with its SHA-256 sum and its signed build record.

Then [bring your codes](https://y3p.app/guide/import), [print your recovery kit](https://y3p.app/guide/backup) and [set up sync](https://y3p.app/guide/sync).

## How it works

```mermaid
flowchart LR
  A["Your computer<br>opens the vault"] <-->|encrypted| S[("Your storage<br>can’t read your entries")]
  S <-->|encrypted| B["Your phone<br>opens the vault"]
```

- **Encrypted before it leaves.** Your entries are sealed on your device with XChaCha20-Poly1305. Your master password goes through Argon2id.
- **A stolen file is not enough.** Each vault also has a random secret key that your storage never gets, so nobody can open a file from there by guessing your password.
- **Every device has the whole vault.** If the storage is gone, your entries are not.
- **One core.** The encryption, the vault and the merging are one Rust library, which every y3p app uses.

Read [how it protects you](https://y3p.app/security), and [what it can't protect you from](https://y3p.app/guide/limits). Found a problem? Please [report it privately](./SECURITY.md).

## A format, not just an app

Your passwords should outlive any app, this one too. So the vault, its merging and its sync are [written down](./spec/README.md), with [test vectors](./vectors/README.md), and from the first release on, every later version opens your vaults and backups. A second program, written only from that text, has to read and write the same bytes as ours.

Build your own client on it, or use our core: [`y3p-core`](./crates/y3p-core) for Rust, and [`@y3p/core`](./packages/core/README.md) for JavaScript.

## Help us break it

Leading AI models from several providers have reviewed y3p in depth, and they call it a serious, solid project. But two big things are missing, and neither is something a small open-source project can buy or build by itself:

- **An audit by independent security experts.** We can't afford one.
- **Feedback from real use,** by people with other devices, websites and habits than ours.

You don't have to trust y3p with your real passwords yet: invented ones are enough. [Try to break it](./CONTRIBUTING.md#try-to-break-it), alone or with your AI agent, and [tell us](https://github.com/NamesMT/y3p/issues/new/choose) what you find, also what was only confusing. Security problems go [here, privately](./SECURITY.md).

And if you are a security expert, that would be amazing!

## Questions

<details>
<summary><b>Really, another authenticator?</b></summary>

Yep. We wanted one that syncs through a place of our own, says plainly what it does with our secrets, and lets us leave with everything.

</details>

<details>
<summary><b>What if I forget my master password?</b></summary>

Nobody can reset it, not even us. But a normal recovery kit opens your backup without it, so print the kit and keep both safe. [Kit and backup](https://y3p.app/guide/backup) shows how.

</details>

<details>
<summary><b>What if this project stops one day?</b></summary>

Your vault is on your devices and keeps working. You can export it, the format is public, and the code is yours to fork.

</details>

<details>
<summary><b>Is it safe to keep codes and passwords in one vault?</b></summary>

It is convenient, but whoever opens that vault has both. If that worries you, turn on **Set up a separate passwords vault next** when you create your first vault, or create a new vault and move your passwords over.

</details>

<details>
<summary><b>What does it cost?</b></summary>

Nothing. y3p is free and open source, and there is nothing to buy.

</details>

## Contributing

Bug reports, ideas, code and [better translations](./locals/locales/LANGUAGES.md) are welcome. [CONTRIBUTING.md](./CONTRIBUTING.md) says how to start, and the [roadmap](./ROADMAP.md) what comes next.

With [Node.js](https://nodejs.org/) 26, [pnpm](https://pnpm.io/) and [rustup](https://rustup.rs/):

```sh
pnpm install
pnpm -F @local/extension run pack   # the extension, in apps/extension/packed
```

| Folder | |
|---|---|
| [`spec/`](./spec/README.md), [`vectors/`](./vectors/README.md) | The format, merging and sync, with test vectors |
| [`crates/`](./crates) | The Rust core, the readers for other apps' files, and the sync server |
| [`packages/`](./packages/README.md) | The core for JavaScript, as WebAssembly |
| [`apps/`](./apps) | The Chrome and Firefox extensions, the web app and the website |
| [`locals/`](./locals) | What the apps share: the interface, its words, storage and sync |

## Licence

[MIT](./LICENSE), except for the [Public Suffix List](./locals/app/src/fill/public-suffixes.txt), which is under the [Mozilla Public License 2.0](https://mozilla.org/MPL/2.0/), and the fonts and word lists in `locals/ui`, which have their licences beside them. The built apps have the notices of everything in them in `licenses.txt`.
