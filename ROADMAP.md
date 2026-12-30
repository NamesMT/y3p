# Roadmap

Where y3p is going: **the open-source authenticator that we would recommend to anybody who wants to own their codes,** and then a full replacement for a password manager, with passkeys. It stays free of accounts, ads and lock-in.

Nothing here has a date, and the order can change. Do you miss something? [Tell us](https://github.com/NamesMT/y3p/issues/new/choose), or [take an item](./CONTRIBUTING.md): open an issue first, so that nobody does the same work twice. Security problems don't belong here: please [report them privately](./SECURITY.md).

## 1. Safe to recommend

- **Ask for the master password** before it is changed, before a new recovery kit and before a pairing code is shown. Whoever forgot it while the vault is still open needs another way out, such as copying everything to a new vault.
- **Better master passwords:** offer five random words, and take no new password under 8 characters. Vaults with a shorter one still open.
- **Releases that anybody can check:** the same bytes on every computer, with proof on GitHub of which code they come from.
- **Easier to move in:** a guide and tests for the text exports of Ente Auth and Aegis, which already work. Then their encrypted files, and those of Proton Authenticator.
- **Small things that help every day:** the next code before the current one ends, the code copied after a password was filled if you want that, and a shortcut that doesn't change the keyboard language on Windows.
- **More browsers:** find out whether older versions of Chrome work, and publish for Edge.
- **Repairs:**
  - The page jumps when it opens with several vaults, because the others appear a moment after the first one.
  - A device that the server refuses is offered “Join as a new device”, which can use up the pairing code.

## 2. Good every day

- **Save a new login, or a changed password, from the page,** when you ask for it. y3p still gets no permanent access to websites.
- **Unlock with a fingerprint, face or security key,** on this device only. The master password and the kit always keep working.
- **Look after passwords:** find reused and weak ones, and warn before a token ends. All of it on your device.
- **Pins** for the entries that you need most.
- **New keys after a theft, step by step.** The [specification](./spec/merging.md#starting-fresh-keys) already says how.
- **Firefox.**
- **Clearer backups and storage:** try out a restore during the setup, help with the settings of common S3 services, and a warning long before a vault is too large to sync.

## 3. Phones and passkeys

- **An Android app** on the same core: fingerprint, filling in other apps and websites, and a login to your storage that lasts.
- **Passkeys.** First their place in the [vault format](./spec/format.md#10-room-for-later-versions), which has room for them: older versions of y3p will keep them. Then making and using them on Android, and in Chrome, one page at a time and only when you ask. They belong in the passwords vault, because a passkey signs in alone.
- **An iPhone app** with the same.

## 4. All of your passwords

- **Move passkeys and passwords between apps** by the open standard for it (FIDO CXF).
- **More to import,** by what people miss most: Bitwarden, 1Password, KeePass.
- **More kinds of content:** fields of your own and separate notes.
- **Desktop apps,** and then **a command line** for scripts and AI agents: off at first, only while you have unlocked the vault, and each tool sees only what you gave it.

## All the time

- **An audit by independent security experts:** first the format and the core, then the extension, then sync and the server. We look for funding. [You can help](./CONTRIBUTING.md#try-to-break-it).
- **The core on npm,** [`@y3p/core`](./packages/core/README.md) and `@y3p/import`, for whoever wants to build on it.

## What we don't plan

| | Why |
|---|---|
| Scripts in every website | Most password managers need them. y3p would lose what makes it safer |
| A short PIN for the extension or the web app | Whoever copies the disk could try all of them |
| Changing risky-looking values in the CSV export | A password would be wrong afterwards, and nobody would notice |
| Compressing the vault | Vaults are small, and the size would say more about what is in them |
| Vaults for families and teams, payment cards | Too much for now, and others do it well |
| Codes that count up (HOTP) | Rare, and two devices can't agree on the count without a server |
