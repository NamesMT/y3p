# The page in the Chrome Web Store

[It is public](https://chromewebstore.google.com/detail/y3p-authenticator-officia/jdinbnhdmjdijmhglhphihcplkpapakl). This is what the owner types into the developer dashboard. `pnpm -F @local/extension run pack --store` makes the zip.

**With Google Drive and OneDrive:** build it with their client ids in `WXT_GOOGLE_CLIENT_ID` and `WXT_MICROSOFT_CLIENT_ID`. Without one, y3p does not offer that service, and without both it has no permission `identity`: then leave these out of the texts below.

**Before you submit it for review:** the summary and the description say “open-source”, so the repository must be public by then, and the privacy policy too.

## Store listing

- **Category:** Privacy & Security
- **Language:** English

**Name:** the store takes it from `chrome.name` in [`chrome.csv`](../../locals/locales/src/sheets/chrome.csv), for each language.

**Summary:** from `chrome.description` there, at most 132 characters.

**Other languages:** the description of each is in [`store`](./store), to be put in beside the English one.

**Small promo tile:** 440×280 px, made from [`icon/promo.svg`](./icon/promo.svg). Its text is outlines of Atkinson Hyperlegible Next, so no font is needed.

**Description:**

```text
y3p = yep, another authenticator, cross-platform

A free and open-source vault for your two-factor codes (TOTP), passwords, passkeys and tokens. It is encrypted on your computer, and you choose where it syncs. Use it as a browser extension and as a web app. Desktop and mobile apps are planned.

BRING YOUR OWN STORAGE
• Sync your devices through your own y3p server, S3-compatible storage, Google Drive or OneDrive
• End-to-end encrypted: whoever runs the storage can't read your vault
• Sync is optional: without it, your vault never leaves your computer. With it, y3p sends the encrypted vault to the storage you chose, and nowhere else

QUICK EVERY DAY
• Copy a code or password with one click
• Fill it in with a shortcut or the small icon beside the field, only when you ask
• Save a login that you typed, or update its password. If you like, y3p asks by itself
• Show an optional button beside password and code fields to choose an entry or generate a password
• Create passkeys for websites and sign in with them, even across domains that share passkeys
• Review reports from websites about renamed accounts or passkeys they no longer accept
• Add codes from a QR code on the page, a picture or your camera
• Import from Google Authenticator, 2FAS, authenticator.cc, Bitwarden (also passkeys) and CSV files with passwords

YOURS ALONE
• No account, no ads, no analytics by default
• Recovery kit and encrypted backups
• Extra lock for the entries that matter most: y3p asks each time before it uses their secrets, even while the vault is open
• Unlock with biometrics or a passkey, if you turn that on
• No lock-in: export everything as a plain file, whenever you want
• Keep passwords in a separate vault if you like

GOOD TO KNOW
Nobody can reset your master password, not even us. So save your recovery kit and export a backup. With the normal kit, that backup opens even if you forget your password or lose this computer. The strict kit also needs your password.
Passkeys don't work on every website. y3p leaves what it can't do to your browser.
```

## Privacy

**Single purpose:**

> y3p is a vault: it stores the user's passwords, passkeys and two-factor codes encrypted, and copies, fills or signs in with them when the user asks.

**Why each permission is needed:**

| Permission | Text |
|---|---|
| `storage` | Keeps the settings, and only in memory (`chrome.storage.session`) the keys and times of open vaults, so that the popup and the full page show the same, and the short login of Google Drive or OneDrive if the user chose one. Session storage also holds up to 16 passkey reports from sites, including account names and IDs, for local review. |
| `unlimitedStorage` | The encrypted vault is stored on the computer. Without this, Chrome could delete it when the disk gets full, and the user would lose their passwords. |
| `alarms` | Locks open vaults when their time is over or the computer slept, and clears a copied password or code from the clipboard after a while. |
| `idle` | Locks the vault when the computer is locked. |
| `activeTab` | Only after the user opens the popup, or uses the shortcut or right-click item: reads the address of this tab to find entries for it, fills the entry that the user chose, scans the visible page for a QR code if the user presses that button, and lets this page use a passkey from the vault, which the user confirms in y3p. |
| `scripting` | Puts the chosen username, password or one-time code into the fields of the current page, after the user asked for it. Passes the passkey requests of a page (`navigator.credentials`) to y3p, and its answers back: in the page that the user opened y3p on, or on all websites if the user turned that on. Also relays site reports about passkeys for review in the popup. All of these scripts are in the package. |
| `clipboardWrite` | Copies a password or code when the user clicks it, and clears it later. |
| `contextMenus` (optional) | The right-click item “Fill with y3p”, which is off until the user turns it on in the settings. |
| `identity` (optional) | Only if the user chooses Google Drive or OneDrive for sync: opens the sign-in page of Google or Microsoft, so that y3p can keep the encrypted vault in a folder of its own there. It is given back when no vault is there any more. |
| Host permissions (optional) | None is asked for at installation. If the user sets up sync, y3p asks for the one address of the server or storage that the user typed, to send the encrypted vault there. The address can be anything, because people run their own servers. If the user turns on “Enable always-on site access”, y3p asks for all https websites and `http://localhost`, to notice when one asks for a passkey (`navigator.credentials`). It also receives passkey reports for local review. If the quick button is on (the default), quick-field.js checks the attributes and labels of the focused field to show a button that opens the popup. It never reads typed values. Without always-on access, it runs only after the user opens y3p on the page. If “Offer to save logins” is on (the switch stands beside that access and can be turned off first), save-login.js reads the account and password when the user signs in, signs up or changes a password. y3p keeps them in memory for at most 5 minutes, and asks whether to save them in the encrypted vault. They are sent nowhere. For a passkey on another domain y3p first checks that domain’s public /.well-known/webauthn list without cookies or a referrer. Sending a credential requires confirmation in y3p. Off by default, and given back when it is turned off. |

**Remote code:** No. All code, also the WebAssembly, is in the package.

**Data usage:** tick **Authentication information** and **Personally identifiable information**, because account names can be email addresses, and **Website content**, because y3p reads the login fields of a page when asked or, if the user turned that on, to offer to save a login, and its requests for passkeys. Then tick all three certifications.

**Privacy policy:** `https://y3p.app/privacy`, which is [`PRIVACY.md`](./PRIVACY.md).

## Distribution

**Public**, free of charge, in all regions.
