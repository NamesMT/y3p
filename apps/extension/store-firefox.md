# The page at addons.mozilla.org

What the owner types into Mozilla’s Developer Hub. This makes the two files, in `apps/extension/packed`:

```sh
pnpm -F @local/extension run pack:firefox
```

- `y3p-<version>-firefox.zip`: the extension.
- `y3p-<version>-firefox-source.zip`: its source, which is the last commit. Mozilla wants it, because the code is bundled. How a reviewer builds it is in [`BUILD-FIREFOX.md`](./BUILD-FIREFOX.md), which is also at the top of the zip.

**With Google Drive and OneDrive:** set `WXT_GOOGLE_CLIENT_ID` and `WXT_MICROSOFT_CLIENT_ID` before, as for the [Chrome Web Store](./store.md). The source then has them too, in `client-ids.env`: they are no secret, and anybody can read them in the extension. Without one, leave that service out of the texts below. Without both, the extension has no permission `identity`: leave out its line in the notes too.

Whoever adds a permission, or sends something new, changes this file too.

## Upload

- **Where to distribute it:** on this site.
- **Compatible platforms:** Firefox alone, not Firefox for Android.
- **Do you need to submit source code?** Yes: the source zip.

## Listing

- **Name:** Mozilla takes it from the manifest, for each language.
- **Add-on URL:** `y3p`, if it is free. Put the address into `FIREFOX_STORE` in [`config.ts`](../website/.vitepress/config.ts) of the website once the page is public.
- **Summary:** `chrome.description` of [`chrome.csv`](../../locals/locales/src/sheets/chrome.csv), for each language. At most 250 characters.
- **Description:** that of the [Chrome Web Store](./store.md#store-listing), and those of [`store`](./store) for the other languages. Leave out the line about unlocking with biometrics or a passkey: Firefox doesn’t offer that to extensions. They say what leaves the computer, as Mozilla’s policies ask.
- **Experimental:** no. **Requires payment:** no.
- **Category:** Privacy & Security.
- **Support website:** `https://github.com/NamesMT/y3p/issues`. The email address is optional, and public.
- **License:** MIT License.
- **Privacy policy:** yes. Paste the text of [`PRIVACY.md`](./PRIVACY.md), or put its address `https://y3p.app/privacy` there.
- **Icon:** Mozilla takes it from the manifest.
- **Screenshots:** 1280×800 px, with invented entries. Mozilla shows the same ones in every language, so leave out texts that are not in the picture itself.

## Permissions

Firefox shows only some of them when somebody installs y3p. The reasons are in the notes below.

**Data collection:** the manifest says `none` as required, and `authenticationInfo` and `personallyIdentifyingInfo` as optional. Mozilla counts everything that leaves the browser, also an encrypted vault that goes to the user’s own server. So y3p asks for both in the click that connects the first storage, and gives them back after the last. This is `src/permissions.ts`.

## Notes for reviewers

Mozilla’s limit for this field may be shorter: then send the rest by a reply to the review.

```text
WHAT IT DOES
y3p is a vault for passwords, passkeys and two-factor codes. Everything is encrypted on the computer. It needs no account.

HOW TO BUILD
Source zip: BUILD-FIREFOX.md at the top has the exact steps for a clean Ubuntu 24.04 on x86-64, with Node.js 26, pnpm 12.30.1 and Rust 1.101.0. Please note that Node.js 24 does not work. After installing these, one command builds it:
sh apps/extension/scripts/build-firefox.sh
The result is in apps/extension/dist-firefox and is the same, byte for byte, as the uploaded files.

HOW TO TEST
1. Click the y3p button, then "Set up y3p" and "Create a vault". Type any names and a master password. Show the kit, write it down, and type the group that y3p asks for.
2. "Add a code": Name "Test", Setup key "GEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQ". Click it in the popup to copy a code.
3. Under "Passwords", add a password with the address of any https website with a login form. Open that website and the popup, and press "Fill on ...".
4. Passkeys: open https://webauthn.io, then the popup of y3p, and press "Register" on the website. A window of y3p asks "Create a passkey?". Press "Create passkey". Open the popup again and press "Authenticate". With Settings, Filling, "Enable always-on site access", it works without opening the popup first.
5. Sync, optional, without an account anywhere. Our server is in the source. In two terminals:
   cargo run --locked -p y3p-server -- serve --data /tmp/y3p-data
   cargo run --locked -p y3p-server -- invite --data /tmp/y3p-data
   In y3p: Settings, Sync, "Set up sync", "A y3p server". Address: http://127.0.0.1:8420, and the invite. Firefox then asks for the address and for the data collection.

DATA
A website gets a filled login or the answer to its own passkey request, only after the user has confirmed it. With sync, it sends the encrypted vault to the storage that the user chose, and nowhere else: a server of their own, S3-compatible storage, Google Drive or OneDrive. We have no server and receive nothing. The optional data collection permissions authenticationInfo and personallyIdentifyingInfo are requested in the click that connects the first storage. For Google Drive and OneDrive, y3p also reads the name or email address of the account, to show it, and keeps it encrypted.

PERMISSIONS
storage: settings, and only in memory (storage.session) the keys of open vaults.
unlimitedStorage: the encrypted vaults, in IndexedDB.
alarms: locks vaults after a time, and clears the clipboard.
idle: locks vaults with the computer.
activeTab, scripting: fills the login form of the current page, or takes a picture of it to read a QR code, only after the user asked for it in the popup, with the shortcut or the right-click item. The same click lets the open page use passkeys: see below.
clipboardWrite: copies a password or code after a click, and clears it later.
contextMenus: an item "Fill with y3p", which is off until the user turns it on in the settings.
identity: only for signing in to Google Drive or OneDrive.
optional_host_permissions: for sync, only the one address of the user's own storage is requested. It can be any address, because people run their own servers. http is possible only for this computer. All websites (https://*/* and http://localhost/*) are requested only when the user turns on "Enable always-on site access" for passkeys. It is off by default, and turning it off gives the permission back. With this access and the optional data permissions, y3p checks the public /.well-known/webauthn list of a requested passkey domain when it differs from the ordinary scope. The HTTPS request contains no cookies, referrer or vault data. The user sees both domains before approving.

QUICK BUTTON
"Show input field quick button" is enabled by default. It runs after the user invokes y3p on a page, or automatically if the user grants always-on site access. The isolated script quick-field.js checks focused field attributes and labels, without reading typed values. Clicking the button opens the extension popup for the user to choose an entry or generate a password.

SAVING LOGINS
"Offer to save logins" stands beside the switch for always-on site access and works only with it. The isolated script save-login.js then reads the account and password in the main frame when the user signs in, signs up or changes a password. The background page keeps them in memory only, for at most 5 minutes, and the page shows a small bar that asks whether to save them. Its button only opens the popup, where the user checks the form and saves. Without always-on access, the popup has a button that reads the fields after a click. Nothing is sent anywhere. Private windows are left out.

PASSKEYS
passkey-page.js and passkey-bridge.js are put into the page that the user opened y3p on, or registered with scripting.registerContentScripts for all websites if the user turned that on. Firefox has no API with which an extension can answer passkey requests, so passkey-page.js runs with world: 'MAIN' and stands in front of navigator.credentials.get and create, and of two functions of PublicKeyCredential that say what is available. Where Firefox supports WebAuthn signals, it passes reports about account names and accepted credentials to the popup for review. Up to 16 reports stay in session memory and expire after 15 minutes. It has no secrets and no extension APIs. What y3p doesn't take goes unchanged to the function of Firefox. passkey-bridge.js runs in the isolated world and passes the request on. The origin is taken from the browser (sender.origin), never from the page. A signature needs a click in a window or popup of y3p. Nothing is drawn into the page, nothing else of it is read, and no list of visited websites is kept.

CODE
No remote code is loaded, and nothing is obfuscated. The JavaScript is TypeScript and Vue, bundled and minified by Vite.
There are two WebAssembly modules, both built from Rust in the folder "crates" of the source: core_bg-*.wasm encrypts and opens vaults, and import_bg-*.wasm reads QR codes and files of other apps in a worker of its own. The policy has 'wasm-unsafe-eval' only for these.
Third-party libraries are release versions from npm and crates.io, in pnpm-lock.yaml and Cargo.lock. licenses.txt in the extension lists them with versions. The main ones are Vue (https://github.com/vuejs/core) and Reka UI (https://github.com/unovue/reka-ui).
The build changes one expression of Vue: locals/ui/scripts/vue-policy.mjs keeps it from asking for a Trusted Types policy, which our stricter policy refuses anyway.
The validator warns about innerHTML in one chunk. That is the code of Vue for v-html and static content, which y3p does not use. The policy also refuses it (require-trusted-types-for 'script').
```
