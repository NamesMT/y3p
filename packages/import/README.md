# @y3p/import

Reads what other apps export, for a y3p vault: QR codes in pictures and camera frames, setup links, exports of Google Authenticator, backups of 2FAS and authenticator.cc, exports of Bitwarden, lists of passwords as CSV, and the JSON of y3p itself. The work is done by the Rust crate [`y3p-import`](https://github.com/NamesMT/y3p/tree/main/crates/y3p-import), compiled to WebAssembly. That module knows nothing of vaults. This package does no other I/O than loading it, and stores nothing.

```sh
npm install @y3p/import
```

The extension and the web app of y3p use it. Before 1.0, its functions can still change in a minor version.

It runs in Node.js and in Chrome. An extension needs `'wasm-unsafe-eval'` in the `script-src` of its content security policy.

## Use

**One worker for one job.** Load this package in a dedicated worker, let it read one file, text or picture, or the frames of one scan, and then end the worker:

```ts
// import-worker.ts
import { loadImport } from '@y3p/import'

globalThis.onmessage = async ({ data: { module, file, password } }) => {
  try {
    const importer = await loadImport(module) // without a module, it loads its own file
    globalThis.postMessage({
      found: importer.readFile(file, password)
    })
  }
  catch (error) { // an error in here never reaches the page by itself
    globalThis.postMessage({ code: error.code })
  }
}
```

- **What it reads can be hostile**, so it must not share its memory with an open vault. It gets no vault, no key and no password of a vault. The one exception is the picture of a recovery kit: what is in it goes straight to the core.
- **Copies of secrets stay in its memory.** Our own code wipes what it used, but the libraries that read JSON and QR codes make copies that cannot be wiped. Only `worker.terminate()` removes them.
- **It can take too long.** A picture made for it takes more than 20 seconds, a usual one less than 2. Set a time limit, and end the worker when it is over.
- `terminate` also ends a scan at once when the user stops it.

Then the page shows everything in `Found` before it adds anything. `toNewEntry` makes of each entry what [`@y3p/core`](https://www.npmjs.com/package/@y3p/core) takes:

```ts
import { toNewEntry } from '@y3p/import'

const items = found.entries.map(toNewEntry)
const already = vault.lookFor(items.map(({ entry }) => entry))
// Show the list, and let the user choose. Then all of the chosen ones in one change:
vault.addEntries(chosen.map(({ entry }) => entry))
```

- `entries` can be added. Their texts and secrets are bytes, because JavaScript cannot wipe a string: use `bytes.fill(0)` when they are no longer needed.
- `leftOut` of `toNewEntry` has the websites that cannot be stored, such as an address with `http`. Name them.
- `earlier` of `toNewEntry` has older versions of the secrets, which only our own export and Bitwarden have: see its documentation.
- `extra.passkey` holds an ES256 passkey from [y3p JSON](https://github.com/NamesMT/y3p/blob/main/spec/export.md) or Bitwarden JSON, including password-protected exports. The first readable one stays with the login, even without a password. Each further one becomes a login of its own. A positive Bitwarden counter switches to counting by time. Wipe the key and PRF bytes with the other secrets.
- `extra.lacks` names what stays behind, including unsupported or unreadable Bitwarden passkeys. Show these even when another passkey was read. A login with only unreadable passkeys is refused as `passkey`.
- `same` of `lookFor` says nothing about the name and notes of an entry, and of a code also nothing about the account and websites. Show which of them differ, because such an entry is not chosen at first.
- `refused` has what cannot be imported, with its name and the reason. Nothing is ever replaced by a usual value, because that would give wrong codes.
- `part` says which part of a Google Authenticator export this is. Collect all parts with the same `export` first.

## Errors

Every error of a call is an `ImportError` with a `code`, and never has anything in it of what was read. An argument of another type gives a `TypeError`.

| Code | Meaning |
|---|---|
| `NotRecognised` | It is nothing that this package reads |
| `RecoveryKit` | It is the code of a recovery kit, not a login code |
| `NeedsPassword` | The file is encrypted |
| `OnlyForAccount` | Only the Bitwarden account that the file is from can open it. The user has to export another one |
| `WrongPassword` | The password opens nothing in the file, or the file was changed |
| `NeedsNewerVersion` | A later version of the other app wrote the file |
| `TooLarge` | Over a limit, or a picture whose length does not fit its size |
| `Damaged` | It looks right, but is cut off or changed |
| `OutOfMemory` | There was not enough memory |
| `ImportStopped` | The module stopped in the middle of a call. Its memory is wiped. `loadImport()` gives a new one, but the same input would probably stop that too |

## Notices

`@y3p/import/licenses.txt` has the licences of all Rust crates in the module, and of Rust's standard library. Whoever ships the module has to ship that file too: the QR reader is under the Apache License 2.0.

## Develop

`pnpm build:core` compiles `crates/y3p-import-wasm` into `pkg/`. `pnpm run test` and `pnpm run build` do that by themselves, and also build `@y3p/core`, which this package uses. It needs Rust: see [CONTRIBUTING.md](https://github.com/NamesMT/y3p/blob/main/CONTRIBUTING.md#set-up).

```sh
pnpm -F @y3p/import test
pnpm -F @y3p/import test:browser # the built package in a Chrome extension: needs `pnpm run build`
```
