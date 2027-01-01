# y3p in Firefox

The extension also works in Firefox 153 or later, on a computer. This page has only what is different there: for the rest, go on with [Get started](./start.md). On a phone, use the [web app](./web.md).

## Install it {#install}

<div v-if="!$frontmatter.firefoxStore">

::: info The extension is not in Mozilla’s store yet
Until then, use the [web app](./web.md#install) in Firefox. You can sync your vault with the extension later.
:::

</div>

1. Open <a :href="$frontmatter.firefoxStore">y3p’s page on addons.mozilla.org</a>. Look at the address: it must begin with `https://addons.mozilla.org/`.
2. Press **Add to Firefox**, then **Add**.
3. Press the puzzle piece in the toolbar, then the gear beside y3p, and choose **Pin to Toolbar**.
4. Press the y3p button in the toolbar, then **Set up y3p**, and [create your first vault](./start.md#first-run).

Firefox updates y3p by itself.

::: warning Never remove y3p
If you remove the extension from Firefox, that deletes your vaults and everything else that y3p has in this browser. [Export a backup](./backup.md#export) before.
:::

## What Firefox asks you {#permissions}

- **When you install it,** Firefox says that y3p can write to the clipboard, which it needs to copy, and that it requires no data collection.
- **When you set up [sync](./sync.md),** Firefox asks whether y3p may reach the address of your storage, and whether it may collect authentication information and personally identifying information. For Google Drive and OneDrive, it asks only the second question.
- **When you turn on [Enable always-on site access](./passkeys.md#before),** Firefox asks for access to all websites.
- **When you scan with the camera,** Firefox asks whether y3p may use it.

Firefox calls it that whenever data leaves the browser, even if it goes to your own server. **We get none of it.** y3p sends your encrypted vault, and only to the storage that you chose. Press **Allow**, or y3p can’t sync.

To take something back, open `about:addons`, choose y3p, then **Permissions and data**. Without them, y3p stops syncing until you allow it again. When you stop syncing the last vault, y3p gives them back by itself.

## What is different from Chrome {#differences}

- **No unlocking with biometrics or a passkey.** Firefox doesn’t offer that to extensions yet, so you type your master password. The [web app can do it](./start.md#passkey).
- **[Passkeys for websites](./passkeys.md) need more clicks.** Without **Enable always-on site access**, open y3p again each time the page has loaded. Requests that a website makes while it loads need that setting, and login boxes from another website inside a page don’t work at all.
- **No private windows.** y3p doesn’t work there, nor if Firefox is set to never remember history.
- **Backups go to your downloads.** Then choose the file again, so that y3p can check it. Only then does it count.
- **Other keys for filling:** open `about:addons`, press the gear and choose **Manage Extension Shortcuts**.
- **Pages where y3p can’t fill:** those of Firefox itself, and some of Mozilla, such as addons.mozilla.org. Copy instead.
- **Less protection from hostile files.** A separate part of y3p reads the pictures and files that you import. In Chrome, the browser cuts it off from the network and from your vaults. In Firefox, y3p does that itself, which is weaker. Import only files that you trust.
