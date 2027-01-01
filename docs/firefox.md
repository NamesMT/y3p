# Firefox

The desktop extension builds for Firefox 153 and newer. See the [build and test commands](../apps/extension/README.md#firefox-153-and-newer). It is unsigned. As in Chrome, the key of an open vault is in `storage.session`, only in memory.

## What differs from Chrome

- Firefox runs the background scripts in an event page. The browser can stop it between events. It has no `storage.local.setAccessLevel`, so injected extension scripts have access to local storage. The fill script does not use it. The vault key stays in session storage.
- Firefox ignores the manifest sandbox. Its import worker starts loading its own Wasm, removes network, storage and worker APIs from the global object, navigator and their prototypes, then accepts jobs. This is weaker than Chrome’s separate origin and network policy. A new API may escape the list.
- Firefox gives a sender’s document ID and origin but no document lifecycle. Filling requires the active tab and a matching document ID from script injection. The direct port and the origin checks still apply.
- Firefox downloads backups. Choose the downloaded file again to verify it. Sync works with a y3p server that accepts Firefox origins, and with S3. A build with client ids has Google Drive and OneDrive too. Google needs one of its own for Firefox: a web application with the address `http://127.0.0.1/mozoauth2/…`, because it takes no domain of somebody else. The two addresses are in `src/platform.ts`.
- Passkeys for websites: opening y3p gives access only to the page that is open. After a reload the access is gone, and registered scripts don’t run without the permission for all websites. So requests that a page makes while it loads need **Enable always-on site access**.
- Firefox has no `document.featurePolicy`, so nobody can tell whether a frame may ask for a passkey. y3p takes requests only from the page itself, and leaves those of all frames to Firefox.
- y3p can’t run in private windows of Firefox: no vault opens there.
- An upload that the popup leaves to the background has 25 seconds, and Firefox ends the background page after 30. The next sync does what was not finished.
- No passkey unlocks a vault: Firefox refuses an extension’s own address for a passkey, and closes the popup when it asks for one.
- Firefox knows `contextMenus` and `identity` only as permissions from the start, and shows neither to the user. A build without client ids has no `identity`. The item in the right-click menu is still off until somebody turns it on.
- Before the first storage is connected, y3p asks for two kinds of data collection. Mozilla counts everything that leaves the browser, also an encrypted vault that goes to a server of one’s own. Firefox goes on sending when the user takes that back in `about:addons`, also one kind alone. So `send` in `locals/app/src/sync/http.ts` asks before every request, and sync is paused, as without the access to the address.

## Automated checks

The manual full-check workflow runs Firefox 153 ESR and 162 headless on Linux x64. The tests install a temporary copy with loopback permissions, open the vault page from the extension and check the import worker after startup. They create a vault and kit, read a QR picture, save entries, reload, lock and unlock, fill a local HTTPS form through the popup, verify a download, let the background page stop before a lock alarm, restore in a fresh profile and connect to the real y3p server. Then they take back one kind of data collection: no request may follow until it is allowed again.

## What Mozilla asks for

Checked on 31 December 2026, in Mozilla’s [policies](https://extensionworkshop.com/documentation/publish/add-on-policies/) and its pages on [source code](https://extensionworkshop.com/documentation/publish/source-code-submission/), [data collection](https://extensionworkshop.com/documentation/develop/firefox-builtin-data-consent/) and [libraries](https://extensionworkshop.com/documentation/publish/third-party-library-usage/). They change: look again before a submission.

| Mozilla wants | y3p has |
|---|---|
| Data collection in the manifest of every new extension, and consent before data leaves | `none` as required and two kinds as optional, asked for with the first storage |
| At least Firefox 140, or an own page for the consent | Firefox 153 |
| The source of bundled or minified code, with a README, a script and lock files, and exactly the same files from it. At most 200 MB | `pack:firefox` makes it, about 7 MB, with [`BUILD-FIREFOX.md`](../apps/extension/BUILD-FIREFOX.md) |
| To know if the build needs something else than Ubuntu 24.04 on ARM64 with Node.js 24 | The instructions and the notes say x86-64 and Node.js 26. Nobody has compared a build on ARM64 yet |
| No remote code, and nothing obfuscated. WebAssembly has no rules of its own: its source counts as source | Both modules are built from `crates` |
| A listing that says what is sent, and notes on how to test | [`store-firefox.md`](../apps/extension/store-firefox.md) |

Mozilla’s validator (`addons-linter`) finds no errors, and gives one warning, about `innerHTML` in Vue. The notes for reviewers explain it.

## For the owner

1. Try the build by hand, with a clean profile, as below.
2. Take screenshots with invented entries, 1280×800 px.
3. Make the repository public, and look that [y3p.app/privacy](https://y3p.app/privacy) is up to date: the listing says “open-source” and links there.
4. For Google Drive: make a client id for Firefox at Google, a web application. In the console of a build that has `identity`, `chrome.identity.getRedirectURL()` gives the address for Microsoft. The one for Google is `http://127.0.0.1/mozoauth2/` and the first part of its host. Or build without these two services.
5. Run `pnpm -F @local/extension run pack:firefox` on Linux x86-64, on the commit of the release.
6. Make a [Mozilla account](https://addons.mozilla.org/developers/) and read the agreement. Choose which name and email address are public.
7. Upload both files, and fill in the page from [`store-firefox.md`](../apps/extension/store-firefox.md). Never change the id `y3p@y3p.app` later: the vaults of the users belong to it.
8. Answer the reviewers, who write by email.
9. When the page is public, put its address into `FIREFOX_STORE` in [`config.ts`](../apps/website/.vitepress/config.ts) of the website. The guide then has the link in all languages, and no longer says that it is not there yet. Change the table in the [README](../README.md#get-y3p) and the [roadmap](../ROADMAP.md) too.
10. For each new version, upload both files again.

## Still to check by hand

Load the unmodified build as the [README](../apps/extension/README.md#firefox-153-and-newer) says. Check on a real computer:

- the size and focus of the popup
- the shortcut, and the right-click item after it was turned on in the settings
- filling, also after the page has changed
- [passkeys on real websites](./hand-checks.md#18-passkeys-on-real-websites), with and without **Enable always-on site access**. After **Use browser or security key**, the question of Firefox must appear without another click on the website
- clearing the clipboard, and locking after sleep and with the screen
- the camera, and a backup from the downloads
- sync with a server and with a real S3 service: the question of Firefox for the address and the data, **Deny**, and taking both back in `about:addons`
- Google Drive and OneDrive, if the build has them

Firefox on Android comes later.

## A key that scripts can't copy

We looked into keeping the key of an open vault as a `CryptoKey` that the browser doesn't hand out, and decided against it. Whoever can run a script in our pages can put such a key into IndexedDB, and Chrome then writes its bytes to the disk: we tried it. What would be left is little, for a large change where vaults are opened and saved. The [extra lock](../spec/lock.md) helps more: the secrets of chosen entries stay encrypted while the vault is open.
