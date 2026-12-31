# What y3p does not protect against

## On your device {#on-your-device}

- **A computer with malware.** It can read what you type, copy and see, and the vault while it is open.
- **Somebody at your computer while a vault is open.** They can see everything but the secrets behind an [extra lock](./extra-lock.md). y3p asks for the master password before a new password or kit, another device, or changes to sync. That stops a quick attacker, but not one who reads the key from the browser’s memory. Lock the vault or the computer before you leave.
- **Somebody who can unlock your device,** if you [unlock with biometrics or a passkey](./start.md#passkey). Whoever knows its PIN, or has a finger or face saved on it, can open the vault too.
- **The clipboard.** Other programs can read it. y3p can’t clear it after you close Chrome, or the tab of the web app that you copied from. The web app often clears it only when you come back to its tab. The clipboard history of Windows can keep a copy too.
- **A browser that deletes your vault.** It can delete everything that the [web app](./web.md#keep-your-vault) saves. Keep a [backup and its kit](./backup.md) away from this device.

## When you sign in {#signing-in}

- **A false website.** The extension doesn’t fill there unless you allow it yourself. It can’t stop you from copying a password or code into it.
- **A false y3p.** A website can draw a box that looks like y3p. y3p never asks for your master password inside a web page, only in its own window, popup and full page.
- **Passkeys that can be copied.** A [passkey in your vault](./passkeys.md) is on every device that syncs it, and in your backups. Whoever opens the vault can sign in with it. Some banks refuse such passkeys. One on a security key can’t be copied.
- **Websites that notice y3p.** Passkeys say that they are from y3p, and a website where y3p is active can notice it. By asking for a passkey, it can also find out whether you may have one for it here.
- **One vault for both.** If passwords and codes are in the same vault, whoever opens it has both. That is also true for passkeys, which often need no code. [Two vaults](./start.md#first-run) with different master passwords are safer.

## If something is lost or stolen {#lost-or-stolen}

- **An easy master password.** Whoever has your device or a copy of its disk can guess without limit. So can whoever has a strict kit, and a backup or a file from your storage. Take a [long one](../security.md#master-password).
- **A normal kit and a backup in the same hands.** Together they open the vault, without a password. So do the kit and a file from your storage. [Keep them in different places](./backup.md#save-your-kit).
- **A stolen device that syncs.** It has the whole vault, behind your master password. Whoever opens it can also change or delete what is in your storage. In Google Drive and OneDrive, they can delete the files without opening it, if the browser is signed in there. [What to do after a theft](./sync.md#remove-a-device).
- **Copies that somebody already has.** A new master password, a new kit or removing a device doesn’t change them. The old password or kit still opens them. [What to do then](./backup.md#someone-may-have-it).
- **Losing everything.** Nobody can reset your master password. If all your devices are gone, you need your kit, and a [backup](./backup.md#restore) or your [synced files](./sync.md#no-device-left). A strict kit also needs the password.
