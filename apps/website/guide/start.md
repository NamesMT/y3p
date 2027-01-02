# Get started

## Choose an app {#choose-an-app}

| App | Who it is for |
|---|---|
| **Chrome extension** | [Chrome 157](../../../docs/chrome-versions.md "Chrome 150 to 156 works too, with fewer features. For example, y3p can’t clear copied passwords from the clipboard by itself.") or later on a computer. It can [fill in websites](./fill.md) and [sign in with passkeys](./passkeys.md), and Chrome is less likely to delete your vault there. [Install it](#install) |
| **Web app** | A quick alternative for all platforms, phone and desktop. On an iPhone or iPad, or in Safari on a Mac, install it **before** you make a vault. [Install the web app](./web.md#install) |

**Firefox on a computer?** There is an extension for it too: [y3p in Firefox](./firefox.md) says how far it is, and what is different.

**Do you have a vault already?** Get the app first. Then, on its first page, choose:

- **Restore a backup**, if you have a backup file and its kit. [How to restore](./backup.md#restore)
- **Join a synced vault**, if you sync it. [With another device](./sync.md#another-device), or [without one](./sync.md#no-device-left)

## Install it from the Chrome Web Store {#install}

1. Open [y3p’s page in the Chrome Web Store](https://chromewebstore.google.com/detail/y3p-authenticator-officia/jdinbnhdmjdijmhglhphihcplkpapakl). Look at the address: it must begin with `https://chromewebstore.google.com/` and end with `jdinbnhdmjdijmhglhphihcplkpapakl`.
2. Press **Add to Chrome**, and confirm.
3. Press the puzzle piece in the toolbar, and pin y3p.
4. Press the y3p button in the toolbar, then **Set up y3p**. The first page opens.

Chrome updates y3p by itself.

::: warning Never remove y3p
If you remove the extension from Chrome, that deletes your vaults and everything else that y3p has in this browser. [Export a backup](./backup.md#export) before.
:::

## Load it from a folder {#load-it-from-a-folder}

You only need this for a version that isn’t in the store, or for one that you made yourself. Here, you update y3p yourself. Download `y3p-extension-<version>.zip` from the [releases](https://github.com/NamesMT/y3p/releases), or [make it yourself](https://github.com/NamesMT/y3p/blob/main/apps/extension/README.md).

1. Unpack the zip to a place that stays, such as `C:\y3p` on Windows. Chrome reads the files there at every start.
2. Open `chrome://extensions`, and turn on **Developer mode** at the top right. Leave it on: without it, Chrome turns y3p off.
3. Press **Load unpacked**, and choose the folder that has `manifest.json` in it.
4. Check the id under the name “y3p authenticator - official”. It must be `jdinbnhdmjdijmhglhphihcplkpapakl`. It is the same wherever the folder is, and your vaults belong to it.
5. Press the puzzle piece in the toolbar, and pin y3p.
6. Press the y3p button in the toolbar, then **Set up y3p**. The first page opens.

## Create your first vault {#first-run}

From here, the extension and the web app are the same.

1. Choose a look, and press **Create a vault**.
2. Give the vault and this device a name.
3. Press **Suggest 5 random words**, write them down, and type them once more. Or type a master password of your own twice, with at least 8 characters. **Nobody can reset it.**
4. To keep codes and passwords apart, turn on **Set up a separate passwords vault next**. That vault needs another password, and its own kit and backup.
5. Press **Create vault**.

## Save your kit {#save-your-kit}

A recovery kit is a code on paper. Without it, a backup opens only on this device, even if you know your master password.

1. Choose **Normal** or **Strict**, and press **Show my kit**. A normal kit helps if you forget your password. A strict one always needs the password too. [Compare them](./backup.md#save-your-kit)
2. Press **Print kit**, or write the code down.
3. Press **I saved it**, type the group that y3p asks for, and press **Confirm**.

## Unlock with biometrics/passkey {#passkey}

The web app and the Chrome extension can also unlock with biometrics or a passkey. Your fingerprint, your face or a PIN is then enough. The passkey can be in Windows Hello, Google Password Manager or iCloud Keychain, for example, or on a security key.

This passkey only opens y3p. [Passkeys for websites](./passkeys.md) are others: y3p keeps those in the vault, and signs you in to websites with them.

1. Open **Settings**, then **Unlocking**, and turn on **Unlock with biometrics/passkey**.
2. Type your master password, and press **Turn on**. Your browser asks where to keep the passkey, and for your fingerprint, face or PIN.

- **Whoever can unlock your device may then open the vault,** also entries with the [extra lock](./extra-lock.md). Leave this off if others know its PIN or that of the passkey, or have a fingerprint on it.
- y3p still asks for your master password from time to time, so that you don’t forget it.
- It counts for one vault on one device. A new master password turns it off.
- If you turn it off, a passkey named “y3p” can stay in your password manager. It opens nothing any more, and you can delete it there.

It needs a recent browser and system, and not every place for passkeys can do it. If yours can’t, y3p says so, and you can choose another one.

## Add your first entry {#first-entry}

1. Press the plus button beside the search field.
2. Type a **Name** and the **Setup key** that the website shows.
3. Press **Save**.

You can also [scan a QR code](./import.md#qr-code) or [bring your codes and passwords from another app](./import.md). For a password, open **Passwords** first.

To copy an entry, click it in the popup of the extension, or tap it in the list on a phone. In a wide window, click it and press **Copy**.

## Save a website’s recovery codes {#recovery-codes}

Many websites give you codes for signing in without your second step. Keep them with the entry:

1. Open the entry in the full page, and press **Edit**, then **Add recovery codes**.
2. Paste the codes, one per line. If they came with numbers or in columns, press **Remove numbers and split columns**.
3. Press **Save**.

To see and copy them, press **Show** under **Recovery codes**. Tick **Used** beside each code that you have used.

**Keep a copy somewhere else too,** such as on paper. If you lose your vault, codes that are only in it can’t help you. They are not your [recovery kit](./backup.md#save-your-kit), which opens y3p.

## Make a backup {#make-a-backup}

[Export a backup](./backup.md#export) now, before you rely on y3p. You are done when you see **Backup saved**. Keep the file and the kit in different places, away from this device.

Next, you can [set up sync](./sync.md).

## Change more {#advanced}

**Settings → Advanced** has what most people never need to change:

- **Delay before passkey buttons work:** half a second at first. It keeps a click meant for the website from answering y3p by accident. Only in the extension.
- **Hide shown passwords after:** 30 seconds at first. It also counts for codes, tokens and notes that you show.
- **Remind me of my master password:** every 7 days at first. It counts if you unlock with biometrics/passkey.
- **Clear copied items after:** in the web app. The extension has it under **Filling**.

## Update the extension {#update}

::: warning Never press Remove
**Remove** in Chrome deletes your vaults and everything else that y3p has on this computer.
:::

Chrome updates the extension from the store by itself. Only if you loaded y3p from a folder:

1. [Export a backup](./backup.md#export).
2. Replace the files in the folder of y3p with those of the new [release](https://github.com/NamesMT/y3p/releases).
3. Open `chrome://extensions`, and press the round arrow on the card of y3p.
