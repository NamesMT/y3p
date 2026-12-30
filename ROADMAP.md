# Roadmap

Where y3p is going: **the open-source authenticator that we would recommend to anybody who wants to own their codes,** and then a full replacement for a password manager, with passkeys. It stays free of accounts, ads and lock-in.

Nothing here has a date, and the order can change. Do you miss something? [Tell us](https://github.com/NamesMT/y3p/issues/new/choose), or [take an item](./CONTRIBUTING.md): open an issue first, so that nobody does the same work twice. Security problems don't belong here: please [report them privately](./SECURITY.md).

## 1. Next

- **The master password before what an attacker would do first:** changing it, making a new recovery kit, adding a device, choosing another storage and ending sync for all devices. The core itself wants it, not only the page.
- **The key of an open vault, kept where scripts can't copy it.** Whoever finds a vault open could then still read it, but not take the key and read later versions. First a trial: how much memory it needs, and whether a vault ever locks too early.
- **New keys after a theft, step by step:** a new vault with everything in it, then the other devices, and at the end the passwords to change on the websites. The [specification](./spec/merging.md#starting-fresh-keys) already says how the vault part works.
- **Firefox.**
- **Unlock with a fingerprint, face or security key,** first in the web app on phones and in the extension. It is off at first, and the master password and the kit always keep working.
- **An extra lock for the entries that matter most,** such as your bank and email: a second encryption that opens only with your fingerprint or the master password, each time. Off at first.
- **Import from Bitwarden,** and a guide and tests for the text exports of Ente Auth and Aegis, which already work. Then the encrypted files of these two, and those of Proton Authenticator.

## 2. Safe to recommend

- **Better master passwords:** offer five random words, and take no new password under 8 characters. Vaults with a shorter one still open.
- **Releases that anybody can check:** the same bytes on every computer, with proof on GitHub of which code they come from.
- **More browsers:** find out whether older versions of Chrome work, and publish for Edge.
- **Repairs:**
  - The page jumps when it opens with several vaults, because the others appear a moment after the first one.
  - A device that the server refuses is offered “Join as a new device”, which can use up the pairing code.

## 3. Good every day

- **Work on every website, if you want that:** a switch, off at first. Then y3p offers to save a new login or a changed password by itself. Without it, one click on the page does the same.
- **Small things that help every day:** the next code before the current one ends, the code copied after a password was filled if you want that, and a shortcut that doesn't change the keyboard language on Windows.
- **Look after passwords:** find reused and weak ones, and warn before a token ends. All of it on your device.
- **Pins** for the entries that you need most.
- **Clearer backups and storage:** try out a restore during the setup, help with the settings of common S3 services, and a warning long before a vault is too large to sync.

## 4. Phones and passkeys

- **An Android app** on the same core: fingerprint, filling in other apps and websites, and a login to your storage that lasts.
- **Passkeys.** First their place in the [vault format](./spec/format.md#10-room-for-later-versions), which has room for them: older versions of y3p will keep them. Then making and using them on Android, and in the browser: by themselves with the switch above, or with one click on the page without it. They belong in the passwords vault, because a passkey signs in alone. The import from Bitwarden then brings its passkeys too.
- **An iPhone app** with the same.

## 5. All of your passwords

- **Move passkeys and passwords between apps** by the open standard for it (FIDO CXF).
- **More to import,** by what people miss most: 1Password, KeePass.
- **More kinds of content:** fields of your own and separate notes.
- **Desktop apps,** and then **a command line** for scripts and AI agents: off at first, only while you have unlocked the vault, and each tool sees only what you gave it. [The plan for it](./docs/command-line.md).

## All the time

- **An audit by independent security experts:** first the format and the core, then the extension, then sync and the server. We look for funding. [You can help](./CONTRIBUTING.md#try-to-break-it).
- **The core on npm,** [`@y3p/core`](./packages/core/README.md) and `@y3p/import`, for whoever wants to build on it.

## What we don't plan

| | Why |
|---|---|
| A short PIN for the extension or the web app | Whoever copies the disk could try all of them |
| Changing risky-looking values in the CSV export | A password would be wrong afterwards, and nobody would notice |
| Compressing the vault | Vaults are small, and the size would say more about what is in them |
| Members with their own rights in a vault, for families and teams | Without a central server, nobody could enforce who may only read, and Google Drive and OneDrive keep each person's files apart. A vault for all of you works today, with one master password, on our server or S3 |
| Payment cards | Too much for now, and others do it well |
| Codes that count up (HOTP) | Rare, and two devices can't agree on the count without a server |
