# y3p for Chrome and Firefox

Yep, another authenticator, cross-platform: a vault for 2FA codes, passwords, passkeys and tokens, encrypted on your computer. No account, and your vault is sent nowhere unless you [set up sync](../website/guide/sync.md): see the [privacy policy](./PRIVACY.md).

From the first release on, every later version opens your vaults and backups.

**How to use it** is in the guide, which is also at [y3p.app](https://y3p.app/guide/start):

- [Get started](../website/guide/start.md)
- [Kit and backup](../website/guide/backup.md)
- [Sync](../website/guide/sync.md)
- [The extra lock](../website/guide/extra-lock.md)
- [Import and export](../website/guide/import.md)
- [Fill in websites](../website/guide/fill.md)
- [Passkeys for websites](../website/guide/passkeys.md)
- [What y3p does not protect against](../website/guide/limits.md)

## Get it

It runs in Chrome 157 or newer, and [from 150 with fewer features](../../docs/chrome-versions.md). [Install it from the Chrome Web Store](https://chromewebstore.google.com/detail/y3p-authenticator-officia/jdinbnhdmjdijmhglhphihcplkpapakl). Each [release](https://github.com/NamesMT/y3p/releases) also has it as `y3p-extension-<version>.zip`, and [Get started](../website/guide/start.md#load-it-from-a-folder) says how to load it from a folder.

## Make it

You need [Node.js](https://nodejs.org/) 26, [pnpm](https://pnpm.io/) and [rustup](https://rustup.rs/). In a copy of the repository:

```sh
pnpm install
pnpm -F @local/extension run pack
```

It has Google Drive and OneDrive only if you give it client ids: see [store.md](./store.md). The word `run` matters: `pack` alone is a command of pnpm. This writes to `apps/extension/packed`:

- `y3p`, the folder for Chrome
- `y3p-<version>.zip`, the same as one file
- `SHA256SUMS`, the SHA-256 of the zip and of each file

[Get started](../website/guide/start.md) says how to load it, and which id it must have.

## Firefox 153 and newer

Build from source with the same tools. After `pnpm install`, run these from the repository root.

```sh
pnpm exec turbo run build --filter=@local/extension^...
pnpm -F @local/extension run build:firefox
pnpm -F @local/extension run test:firefox
```

The last command needs Linux x64, OpenSSL and tar with xz. It downloads two pinned Firefox releases. To try the unsigned build, open `about:debugging#/runtime/this-firefox`, choose **Load Temporary Add-on** and select `apps/extension/dist-firefox/manifest.json`. Use a test profile and invented data. Temporary extensions disappear at restart.

For Mozilla’s store, `pnpm -F @local/extension run pack:firefox` makes the extension and its source: see [store-firefox.md](./store-firefox.md) and [BUILD-FIREFOX.md](./BUILD-FIREFOX.md).

Firefox offers a y3p server and S3, and Google Drive and OneDrive in a build with [client ids](./store-firefox.md). Use a server version that accepts Firefox extension origins. For backups, choose the downloaded file again so y3p can verify it. See [Firefox differences and checks](../../docs/firefox.md).

## For developers

The key in the Chrome manifest gives the fixed id. It is the public key of y3p in the Chrome Web Store, so a folder that you load yourself has the same id as the extension from the store, and your vaults stay when you change from one to the other. The store refuses a zip with a key: `pnpm -F @local/extension run pack --store` makes one without it.

The same source always gives the same files. [`docs/hand-checks.md`](../../docs/hand-checks.md) has what only a person can check, and [`AGENTS.md`](../../AGENTS.md) how the code is built.
