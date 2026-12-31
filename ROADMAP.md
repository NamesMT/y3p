# Roadmap

Our first goal is an open-source authenticator you can rely on even if you lose your phone. Your codes work offline. You choose where to sync, if anywhere. No y3p account, no ads, no analytics by default.

We also want y3p to replace your password manager. The extension already [signs in to websites with passkeys](https://y3p.app/guide/passkeys). These are priorities, with no fixed dates.

## 1. Before the first release

- **Settle the [vault format](./spec/format.md#10-room-for-later-versions).** Use sample files with new kinds of secrets, such as a website’s recovery codes. Check what an older app does when you lock an entry, sync, restore a backup, export or move entries between vaults. It should tell you what it can’t do and leave those secrets intact.
- **Make upgrades safe.** Keep sample vaults, backups and kits from the first release. Test each update with them, including when one device stays on the old version.
- **Help people choose a strong master password.** Offer five random words and raise the minimum length for new passwords.
- **Practise recovering a lost vault.** Ask people new to y3p to import test accounts and check their codes. Can they sign in again on another device with only what they saved? Try both kinds of [recovery kit](https://y3p.app/guide/backup), including the strict kit that also needs the master password from the time of the backup.
- **Check the release on real devices.** [Try it by hand](./docs/hand-checks.md), including offline use, sync, locking, passkeys on real websites, updates and a screen reader. Publish checksums and signed build records for the extension, web app and server. Show how to verify them.

## 2. Make it easy to switch

- **Publish the first release,** and the extension in the Chrome Web Store, where it is waiting for its review. Test the switch from a manually installed release and show when to back up and restore.
- **Finish [Firefox](./docs/firefox.md) for computers.** It is ready to submit to Mozilla, after a check by hand. Unlocking the vault with a passkey is already an option in Chrome and the web app. The Firefox extension still needs [support from Mozilla](https://bugzilla.mozilla.org/show_bug.cgi?id=1693562) for that.
- **Bring your codes.** Test and document the plain text exports from Ente Auth and Aegis. Show which accounts came over and which to keep in the old app. Add encrypted imports from these apps and Proton Authenticator in order of demand.
- **Keep a working backup.** Offer a practice restore that leaves your vault alone. Check that your kit opens a backup you choose. Warn before a vault grows too large to sync.
- **Make self-hosting easier.** Walk through setup and recovery with a [y3p server](./crates/y3p-server/README.md) or a common S3 service.

## 3. On your phone

The [web app](https://y3p.app/guide/web) works on phones today. Install it before making a vault on an iPhone or iPad. Installing the web app lets you open it from an icon. To offer passkeys to other apps, y3p needs an [Android credential provider](https://developer.android.com/identity/sign-in/credential-provider) or an [Apple credential provider extension](https://developer.apple.com/documentation/authenticationservices/ascredentialproviderviewcontroller/).

- **Android first.** Start with codes and passwords offline, QR scanning, fingerprint unlock and restoring an encrypted backup. Use the same core as the extension. Test sync with the extension before adding more storage services.
- **Next on Android,** fill in codes and passwords in apps and on websites, and sign in there with passkeys.
- **Then iPhone.** Start with the same essentials. On both platforms, test moving to a new phone when the old one is gone.

## 4. Everyday use

Smaller improvements can ship while we work on the phone apps.

- **Get to a code faster.** Pin frequent accounts, see the next code just before the current one expires and use a default shortcut that avoids switching keyboard languages on Windows.
- **Save a website’s recovery codes** with its entry. Mark each one as used and keep those marks when two devices sync.
- **Save or update a login** from the extension. If you want automatic offers, turn on access to all websites. This is off by default.
- **Find weak or reused passwords and duplicate entries** on your device. Warn before a token expires.

## 5. Longer term

- **Move passkeys and passwords between apps** with FIDO Credential Exchange. First test the [exchange format](https://fidoalliance.org/specs/cx/cxf-v1.0-ps-errata-20260309.html) against the Bitwarden and y3p imports. Report anything that would be lost before saving. Test [direct transfers](https://fidoalliance.org/specs/cx/cxp-v1.0-wd-20241003.html) separately with another provider.
- **Passkeys that count on several domains.** Some companies use one passkey on all of their domains (“related origins”). Before offering a passkey across domains, check the [list published by the original domain](https://web.dev/articles/webauthn-related-origin-requests). Show both domains for approval. Today, y3p leaves these requests to the browser.
- **Listen when a website says that a passkey is gone or renamed** (“signals”). Use [WebAuthn signals](https://www.w3.org/TR/webauthn-3/#sctn-signal-methods) to flag credentials the site no longer accepts and suggest account name changes. Ask before changing anything. Never delete a passkey automatically.
- **Import from 1Password and KeePass.** Add custom fields and separate notes.
- **Save encrypted backups automatically** to a folder you choose, where the browser allows it. Keep earlier backups and tell you if a save fails.
- **Explore an offline backup reader** you can keep with your backups, so you can get your entries out without installing y3p. The same kit and password rules would apply.
- **Consider Edge and older Chrome versions** where there’s demand and we can test them regularly.
- **Desktop apps** could later support an optional [command line](./docs/command-line.md) for one-time codes.

## Throughout

- Seek funding for an **independent security audit**, starting with the format and core. Ask for a public report covering what was checked and what was fixed. Then cover the extension, web app, sync and server.
- Find more testers, reviewers for each language and a second maintainer. [Here’s how to help](./CONTRIBUTING.md#try-to-break-it).
- Publish [`@y3p/core`](./packages/core/README.md) and [`@y3p/import`](./packages/import/README.md) on npm for other apps to use.

## What we don’t plan

| Feature | Why |
|---|---|
| A short PIN of y3p’s own in the browser | Someone with a copy of the disk could try every PIN. |
| Changing passwords to make CSV files safe for spreadsheets | Other apps need the exact password. Open the file in a password manager. |
| Compressing vaults | Most vaults are small, and compression can reveal more about their contents through file size. |
| Separate access rights for family or team members | Everyone who shares a vault can keep a full copy. |
| Payment cards | We’re concentrating on sign-in. |
| Counter-based codes (HOTP) | Two offline devices can use the same counter. |

[Suggest something](https://github.com/NamesMT/y3p/issues/new/choose) or [contribute](./CONTRIBUTING.md). Please [report security problems privately](./SECURITY.md).
