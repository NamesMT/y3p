# Firefox

The desktop extension builds for Firefox 153 and newer. See the [build and test commands](../apps/extension/README.md#firefox-153-and-newer). It is unsigned. As in Chrome, the key of an open vault is in `storage.session`, only in memory.

## What differs from Chrome

- Firefox runs the background scripts in an event page. The browser can stop it between events. It has no `storage.local.setAccessLevel`, so injected extension scripts have access to local storage. The fill script does not use it. The vault key stays in session storage.
- Firefox ignores the manifest sandbox. Its import worker starts loading its own Wasm, removes network, storage and worker APIs from the global object, navigator and their prototypes, then accepts jobs. This is weaker than Chrome’s separate origin and network policy. A new API may escape the list.
- Firefox gives a sender’s document ID and origin but no document lifecycle. Filling requires the active tab and a matching document ID from script injection. The direct port and the origin checks still apply.
- Firefox downloads backups. Choose the downloaded file again to verify it. Sync works with a y3p server that accepts Firefox origins, and with S3. A build with client ids has Google Drive and OneDrive too. Google needs one of its own for Firefox: a web application with the address `http://127.0.0.1/mozoauth2/…`, because it takes no domain of somebody else. The two addresses are in `src/platform.ts`.
- y3p can’t run in private windows of Firefox: no vault opens there.
- An upload that the popup leaves to the background has 25 seconds, and Firefox ends the background page after 30. The next sync does what was not finished.
- No fingerprint, face or security key unlocks a vault: Firefox refuses an extension’s own address for a passkey, and closes the popup when it asks for one.
- Firefox uses `contextMenus` as an optional permission. The build has no Chrome key. A build with client ids has the permission `identity` from the start, because Firefox can’t ask for it later.

## Automated checks

The manual full-check workflow runs Firefox 153 ESR and 162 headless on Linux x64. The tests install a temporary copy with loopback permissions, open the vault page from the extension and check the import worker after startup. They create a vault and kit, read a QR picture, save entries, reload, lock and unlock, fill a local HTTPS form through the popup, verify a download, let the background page stop before a lock alarm, restore in a fresh profile and connect to the real y3p server.

## Before it is published

The guide on the website says nothing about Firefox yet: how to install it, private windows, and that the reader of files is less isolated than in Chrome.

## Still to check by hand

Use a clean profile with the unmodified build. Check toolbar sizing and focus, the shortcut and right-click menu, granting and revoking host access, filling after navigation, clipboard clearing, camera permission, downloads and sleep or screen lock on a real computer. Check S3 with a real service. Signing and Mozilla store submission are pending. Firefox on Android comes later.

## A key that scripts can't copy

We looked into keeping the key of an open vault as a `CryptoKey` that the browser doesn't hand out, and decided against it. Whoever can run a script in our pages can put such a key into IndexedDB, and Chrome then writes its bytes to the disk: we tried it. What would be left is little, for a large change where vaults are opened and saved. The extra lock of the [roadmap](../ROADMAP.md) helps more: chosen entries stay encrypted while the vault is open.
