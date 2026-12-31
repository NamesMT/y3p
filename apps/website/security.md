# How it protects you

Your device encrypts your entries before it saves or syncs them. y3p never sends us your vault, master password or kit.

[What y3p does not protect against](./guide/limits.md) · [Report a problem privately](../../SECURITY.md)

## Who can see what? {#who-can-see-what}

| Somebody has | What they can do |
|---|---|
| **A file from your storage** | Not read your entries, and not guess your password: they lack the [secret key](#master-password). |
| **Your device, or a copy of its disk** | Not read your entries while the vault is locked. But they can guess your password without limit. |
| **Your vault while it is open** | Read and change everything. Only the secrets behind an [extra lock](./guide/extra-lock.md) they can’t read, but replace or delete. |
| **A normal kit, and a backup or a file from your storage** | Read everything, without your password. |
| **A strict kit, and a backup or a file from your storage** | Not read your entries without the password from the time of that file. But they can guess it without limit. |

**Whoever runs your storage** also sees your internet (IP) address, when you sync, how many devices you have and how large the files are. They can delete files, hold new ones back or give out old ones. y3p tells you if a file is missing, or older than one that your devices know. It can’t tell you about a newer one that they don’t know yet. Each device has the whole vault.

The [privacy policy](./privacy.md) lists everything that is stored and sent.

## Who can change the app? {#who-can-change-the-app}

- **The extension from a folder:** whoever gave you the files, and whoever can change them on your computer.
- **An extension from the Chrome Web Store:** whoever publishes it there. Chrome checks its signature.
- **[The web app](./guide/web.md):** whoever controls its host, each time the app updates. A changed copy could read your password. The app loads no scripts from other sites.

You can [check the files of the web app](../web/README.md#check-a-deployment) against the sums published with each deployment. GitHub keeps them for 90 days.

## Your master password and secret key {#master-password}

**Argon2id** turns your master password into a key. Each guess needs 64 MiB of memory.

Each vault also has a random **secret key**, and the password opens nothing without it. It is on your devices, in a **strict** kit and in pairing codes, but never in the files of your storage.

**A copy of your device’s disk can have both the encrypted vault and its secret key.** Then only your master password protects it, so take a long one, such as 5 random words.

A **normal** kit has a random code instead, which opens the vault without the password. [Keep it away from your backup](./guide/backup.md#save-your-kit).

## Your entries {#entries}

They are encrypted with **XChaCha20-Poly1305**, with a new key for each file. If somebody without the key of the vault changes a file, y3p notices and refuses it.

[The start of each file](../../spec/format.md#3-file-layout) is not encrypted. It has random ids, how often the device has saved, whether there is a normal kit, and about when the password or kit last changed. Files grow in steps of 32 KiB, so their size says only roughly how much is in them.

## When two devices disagree {#two-devices}

Each device writes only its own file and reads those of the others. If two devices change the same password, code, token or note, y3p keeps both versions and shows you. If they change the same name, account or website, only the later change stays.

A device that you remove can’t come back by itself, and y3p takes over what it saves later only if you say so. It keeps what it already has: after a theft, also change your important passwords on their websites, and set up the two-factor codes there again. [All steps](./guide/sync.md#remove-a-device).

## Websites, QR codes and imports {#websites}

The extension [fills](./guide/fill.md) only when you ask, only on websites that you allowed for that entry, for good or once, and never into a box that a page shows from another website.

It signs in with a [passkey](./guide/passkeys.md) only after you press a button in y3p, on the passkey’s own website or a [related site](./guide/passkeys.md#related-origins) that the original domain explicitly allows. The browser says which website is asking, not the page. The website gets a signature, never the private key.

QR codes and files of other apps are read apart from the rest, without access to the network. That part never gets your master password or an open vault, and it sees your kit only if you scan it or open a picture of it.

## How it is checked {#checked}

- Thousands of automated tests, also in real browsers.
- Random and damaged data is thrown at what reads vaults, codes, pictures and files of other apps.
- Many simulated devices change a vault at random, over a bad network. No saved value may get lost.
- [A second program](../../tools/second-reader/README.md), written only from the [public format](../../spec/README.md), must read and write the same bytes. There are [test files](../../vectors/README.md) for your own.
- AI models from several providers review the code, separately from each other.

**Still missing:** an audit by independent security experts. [You can help](https://github.com/NamesMT/y3p/blob/main/CONTRIBUTING.md#try-to-break-it).

The format is public, so your data does not depend on this app. Until the first release it can still change. From then on, every newer y3p opens older vaults.
