# Firefox: a plan

Nothing of this is built. It says how y3p comes to Firefox, together with a key that scripts can't copy, and what we measured for it in December 2026 with small extensions in Firefox 162 and 153 and Chrome 157 and 161.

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

## What Firefox does in another way

| | What we do |
|---|---|
| It ignores the manifest's `sandbox`, so the worker that reads pictures and files could use the network | That worker removes everything for network, storage and other workers before it reads anything. This is weaker than Chrome's rule, and the page about limits says so |
| No window for choosing where a file is saved | It downloads, and y3p asks for the file again to check it: the web app does that already |
| The background page is stopped after a short time, as in Chrome | Nothing: ours keeps nothing in memory |
| The right-click menu, `menus` in Firefox | One name for both |
| Another address for signing in to Google and Microsoft | Their settings need it too. Until then, Firefox has our server and S3 |

The oldest version is Firefox 153, the one with long support.

## Steps

1. **The key,** in Chrome first: the core opens a vault from what the browser derives. The tests check that no page, message or storage has the bytes.
2. **A build for Firefox** from the same source, with a manifest of its own and the same checks as Chrome's.
3. **Tests in Firefox:** the everyday ones of the extension, here and in the full checks.
4. **By hand:** the popup, asking for a permission from it, the shortcut, filling, and the window of a real computer that sleeps.
5. **Mozilla's store.** It wants the source and a build that it can repeat.

Firefox on Android comes later: its popup and permissions work in another way.
