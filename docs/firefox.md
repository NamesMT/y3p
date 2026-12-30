# Firefox

The desktop extension builds for Firefox 153 and newer. See the [build and test commands](../apps/extension/README.md#firefox-153-and-newer). It is unsigned. The work on the key below is still planned. Both builds keep the open vault key as bytes in `storage.session`.

## The key of an open vault

Today, an open vault has its key as bytes in the memory of the browser, where every page of y3p can read them. Whoever gets to run a script there, for example with the developer tools, can take the key along, and with it open later versions of the vault too.

A key of the browser itself (`CryptoKey`, not extractable) can be used but not read. The browser gives out only what we derive from it. Where it lives while no page is open differs:

| | Chrome | Firefox |
|---|---|---|
| `storage.session` | takes only plain data, so not such a key | keeps the key itself |
| So it is kept in | a hidden page of the extension (`chrome.offscreen`) | `storage.session`, as today |
| Read from another page | yes | yes |
| Copying the key out | the browser refuses | the browser refuses |

- **Never in IndexedDB:** the browser would write the key to the disk, where the vault lies too.
- **What it doesn't stop:** whoever finds a vault open can still read what is in it at that moment. The key only stops them from coming back later.
- **If the hidden page ends,** for example after a crash, the vaults lock. Nothing is lost.
- **The format** needs one small change: the key of an update code for another storage is made from the bytes of the vault key today.

## What differs from Chrome

- Firefox runs the background scripts in an event page. The browser can stop it between events. It has no `storage.local.setAccessLevel`, so injected extension scripts have access to local storage. The fill script does not use it. The vault key stays in session storage.
- Firefox ignores the manifest sandbox. Its import worker starts loading its own Wasm, removes network, storage and worker APIs from the global object, navigator and their prototypes, then accepts jobs. This is weaker than Chrome’s separate origin and network policy. A new API may escape the list.
- Firefox gives a sender’s document ID and origin but no document lifecycle. Filling requires the active tab and a matching document ID from script injection. The direct port and the origin checks still apply.
- Firefox downloads backups. Choose the downloaded file again to verify it. Sync supports a y3p server that accepts Firefox origins and S3. Google Drive and OneDrive still need sign-in support.
- y3p can’t run in private windows of Firefox: no vault opens there.
- An upload that the popup leaves to the background has 25 seconds, and Firefox ends the background page after 30. The next sync does what was not finished.
- Firefox uses `contextMenus` as an optional permission. The build has no Chrome key or identity permission.

## Automated checks

The manual full-check workflow runs Firefox 153 ESR and 162 headless on Linux x64. The tests install a temporary copy with loopback permissions, open the vault page from the extension and check the import worker after startup. They create a vault and kit, read a QR picture, save entries, reload, lock and unlock, fill a local HTTPS form through the popup, verify a download, let the background page stop before a lock alarm, restore in a fresh profile and connect to the real y3p server.

## Before it is published

The guide on the website says nothing about Firefox yet: how to install it, private windows, and that the reader of files is less isolated than in Chrome.

## Still to check by hand

Use a clean profile with the unmodified build. Check toolbar sizing and focus, the shortcut and right-click menu, granting and revoking host access, filling after navigation, clipboard clearing, camera permission, downloads and sleep or screen lock on a real computer. Check S3 with a real service. Signing and Mozilla store submission are pending. Firefox on Android comes later.
