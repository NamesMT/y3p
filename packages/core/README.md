# @y3p/core

The y3p vault core for JavaScript: it creates, opens, edits, merges and seals encrypted vaults. The work is done by the Rust crate [`y3p-core`](https://github.com/NamesMT/y3p/tree/main/crates/y3p-core), compiled to WebAssembly. This package does no other I/O than loading that, and stores nothing.

```sh
npm install @y3p/core
```

The extension and the web app of y3p use it. Before 1.0, its functions can still change in a minor version.

It runs in Node.js 26 or newer, and in Chrome in a page, a worker, an extension page and an extension service worker. An extension needs two things:

- `'wasm-unsafe-eval'` in the `script-src` of its content security policy.
- A background service worker that is an ES module: `"type": "module"` in the manifest. What a bundler makes of it has to be one too, because the package finds its WebAssembly file with `import.meta.url`, which is a syntax error in a classic script.

## Use

```ts
import { loadCore, toUtf8 } from '@y3p/core'

const core = await loadCore() // inside of a function in a service worker
const clock = { storageMs: null, jumpedMs: 0n }

const { vault, kit } = core.createVault({
  password: toUtf8(input.value),
  setting: 'standard',
  vaultName: 'Home',
  deviceName: 'Laptop',
  kit: 'normal',
  clock,
})
const id = vault.addEntry('password', [
  { type: 'name', value: 'Example' },
  {
    type: 'password',
    value: toUtf8('a secret')
  },
])

// In one transaction, and under a lock that all tabs share
const saved = vault.seal(null) // null: nothing is saved yet
await save(saved, vault.id(), vault.device(), vault.secretKey())
vault.confirmSaved(saved)
```

- **Confirm every save** with `vault.confirmSaved`. The type `Saved` shows the whole transaction.
- Results that can mean several things have a `type`, for a `switch` that TypeScript checks for completeness.
- `null` stands for nothing. 64-bit numbers, such as dates in milliseconds, are `bigint`. Ids are `Uint8Array`.
- Give the address of a website the form of `websiteAddress` before you store it. `coversWebsite` says whether a stored one belongs to a page. Neither needs a vault or the loaded core.
- All calls run to their end at once. The ones that hash a password take long enough to freeze a page, so make them in a worker.

[`spec/merging.md`](https://github.com/NamesMT/y3p/blob/main/spec/merging.md) says what a client has to do to sync: rounds in section 7, questions in section 8, uploads in section 9 and new devices in section 10. The end of section 6 is about adding the entries of another app, section 12 about comparing with a backup or another copy, bringing values back, and what a backup lacks, and section 13 about copying entries to another vault.

## Locked entries

The user can put an extra lock on an entry. Its secrets are then encrypted once more, with a key that an open vault does not have: [`spec/lock.md`](https://github.com/NamesMT/y3p/blob/main/spec/lock.md). A call that needs this key gives `Locked`, and has a counterpart that takes it.

```ts
// For one action, after the user has typed the master password
const lock = vault.openLock({ credential })
const key = lock.entry(id)
lock.wipe()
try {
  vault.lockEntry(key)
  show(vault.revealLocked(key, 'password'))
}
finally {
  key.wipe()
}
```

- `openLock` takes the master password or the kit, and `openLockWithPasskey` what a passkey gives. The key of the open vault is never enough. `core.openLock` is for a backup whose vault is not open.
- `EntrySummary.sealed` says which secrets in use need the key. Ask for the credential by that, never by `locked` alone.
- After `lockEntry`, call `vault.sealCopy` with its key for every earlier copy that you keep, or with those of several entries at once, and seal the drafts of the entry with `key.sealDraft`. Tell the user that backups, storage and other devices can still have the secrets without the extra lock.
- `partlyLocked` says that another device brought a secret that has no lock yet. The next `lockEntry` or `editLocked` locks it too.
- `compare`, `bringBack` and `copyTo` look into two vaults, or two copies of one, and take the keys of both as `Locks`.

## Passkeys for websites

These sign in to a website. A device passkey that opens the vault has a separate purpose and key.

- Take the origin and any top origin from the browser. Check the RP ID with `coversRpId` and the Public Suffix List before asking the user. The core has no copy of the list.
- Ask for each request in the extension. Pass a `Lock` only if the user just verified their identity for this request. A locked passkey always needs that step. For PRF inputs or a site that requires verification, `openVaultVerifies` is the alternative. It tells the site that the user was verified because the vault is open. Anybody at an open vault can then sign in there, so decide that on purpose.
- `vault.createSitePasskey` makes a new entry. Save it before returning the attestation to the website. `vault.signIn` returns an assertion without changing the vault. Wipe PRF results after delivery.
- A `sitePasskey` edit imports a passkey into a new entry. Only `vault.exportSitePasskeys` returns private keys. It needs fresh approval even for an open vault. Check each result before reporting a complete export and wipe the key and PRF secret after use.

See [the protocol](https://github.com/NamesMT/y3p/blob/main/spec/passkeys.md) and [the JSON export](https://github.com/NamesMT/y3p/blob/main/spec/export.md).

## Secrets

The core wipes keys, passwords and contents from its own memory: after a call what that call needed, and with `vault.lock()` everything of that vault. Only a pairing code that was read belongs to no vault: joining uses it up, and otherwise `pairing.wipe()` wipes it. Another copy of a vault is wiped earlier with `copy.wipe()`. **The keys of locked entries, `Lock` and `EntryLock`, are not wiped by `vault.lock()`:** call their `wipe()` when the action is over, also after an error. Memory of JavaScript is different:

- **JavaScript cannot wipe a string.** It stays in memory until the browser gets around to reusing that memory. So this package takes passwords, codes and secrets as bytes. Wipe them after the call with `bytes.fill(0)`.
- Make these bytes with `toUtf8`, not with `TextEncoder`: that silently turns broken text into another password.
- What people read has to be a string: `reveal`, `code`, `list`, recovery kits, codes for other devices, and the login of a `Storage`. Ask for it only when it is shown, and do not keep it. `core.drawKit` gives the QR code of a kit as bytes: wipe those too.
- After a new password or kit, also one from another device, the earlier copies that you keep still open with the old one, until you write them again with `vault.rewriteCopy`.
- The vault key leaves the core as `vault.sessionKey()` for `chrome.storage.session`. The device also saves a separate secret key beside the vault, from `vault.secretKey()` or `secretKey` when a device joins or restores. It is calculated from the vault key and is in no vault file.
- `vault.sealForPasskey()` gives the key of the vault and that of its locked entries, each encrypted with another secret of a passkey, to save on this device. `core.openWithPasskey()` opens the first, and `vault.openLockWithPasskey()` the second. Ask the passkey for the second secret only when the user opens a locked entry.

## Errors

Every error of a call is a `Y3pError` with a `code`, and never has anything from a vault in it. [`spec/README.md`](https://github.com/NamesMT/y3p/blob/main/spec/README.md) explains the codes of the core. Two more are from this package:

| Code | Meaning |
|---|---|
| `HandleUsed` | The vault was locked, or something was used up that works only once |
| `CoreStopped` | The core stopped in the middle of a call, for example without memory. Its memory is wiped, and every vault that was open is gone. Call `loadCore()` again and unlock what is saved |

## Develop

`pnpm build:core` compiles `crates/y3p-wasm` into `pkg/`. The tests and the build do that by themselves. It needs Rust: see [CONTRIBUTING.md](https://github.com/NamesMT/y3p/blob/main/CONTRIBUTING.md#set-up).

```sh
pnpm -F @y3p/core test
pnpm run test:browser # the built package in a Chrome extension
```

`test:browser` needs Chromium once: `pnpm -F @y3p/core exec playwright install chromium`.

[How fast it is](https://github.com/NamesMT/y3p/blob/main/docs/speed.md), measured in December 2026.
