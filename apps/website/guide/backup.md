# Kit and backup

**You need both.** The backup file has your entries, and only the recovery kit opens it on another device. The master password alone does not. Keep the two apart, and neither only on this device.

**Lost your device?** [Restore a backup](#restore). **Lost your password?** [See what still helps](#forgot-password).

## Save your kit {#save-your-kit}

You choose a kit when you create a vault. If you skipped that, press **Save a recovery kit** in **Settings → Backup and recovery**. Each vault needs its own kit and backup.

| Kit | What opens a backup |
|---|---|
| **Normal** | The kit alone. It helps if you forget your master password, but anyone with the kit and the file can open it. |
| **Strict** | The kit and the master password from the time of the backup. If you forget that password, the kit can't help. |

1. Choose one, and press **Show my kit**. y3p shows it only this once.
2. Press **Print kit**, or write the code down. Scan it only with y3p: some other apps send what they read to a search engine.
3. Press **I saved it**, type the group that y3p asks for, and press **Confirm**.

## Export a backup {#export}

1. In **Settings → Backup and recovery**, press **Export a backup** or **Export a new backup**.
2. Press **Export encrypted backup**, and save the file. Keep the name that y3p suggests, which is new each time.
3. y3p reads the file back to check it. Chrome may warn that “this site can see edits you make”: that is y3p, so allow it. If you see **Choose a file** instead, choose the backup that you just downloaded.
4. Wait for **Backup saved**. Only then it counts. Press **Done**, and copy the file to a USB stick or another computer.

::: warning Never save over an old backup
Chrome empties the old file first. If something goes wrong in that moment, for example the vault locks, you have neither the old backup nor the new one.
:::

Export backups even if you sync: what you delete goes to every device, and a storage can lose files.

## Restore a backup {#restore}

You need the backup file and the kit from the time of the backup. The name that y3p gave the file ends with the short name of that kit and `.y3p`. **Try this once before you need it**, in another browser profile.

1. [Get y3p](./start.md#choose-an-app) on the new device. On its first page, press **Restore a backup**, then **Choose a file**.
2. Type the **Kit code** and press **Open backup**, or press **Scan the kit instead**. For a strict kit, y3p then asks for the master password from the time of the backup.
3. Give the device a name. With a normal kit, also choose a new master password.
4. Press **Restore this vault**, and look whether everything is there.

If y3p already has a vault on that device, **Restore a backup** is in **Settings → Backup and recovery**.

**No backup file?** If you synced, the newest kit can also [open the vault in your storage](./sync.md#no-device-left).

## Forgot your master password? {#forgot-password}

Nobody can reset it for you. These can still help:

- **The vault is still open on one of your devices:** press **Change password** there, in **Settings → Backup and recovery**. When it asks for the old one, press **Copy everything to a new vault**.
- **The vault is locked, and you have its newest kit, a normal one:** press **Use a recovery kit code** on the lock screen.
- **You have a backup and its normal kit:** [restore it](#restore) on another device or in another browser profile. Where the vault still is, y3p asks for its password first.

A strict kit does not help without the password.

## Replace a kit or password {#replace}

In **Settings → Backup and recovery**, press **Make a new kit** or **Change password**. Then [export a new backup](#export), because older ones don't change:

- **A normal kit** opens only the backups from its own time. Keep it as long as you keep those.
- **A strict kit**, old or new, opens every backup of its vault, but only with the master password from the time of that backup.

**If you left before you confirmed a new kit,** make another one now, with **Save a recovery kit**. Until then, the old kit still opens the vault on this device, but an old normal kit opens no backup that you export now.

## Someone may have your kit or password {#someone-may-have-it}

**A new one is not enough.** Whoever has an old copy of the vault can still open that. And every strict kit of a vault opens it for ever, together with the master password. Only a new vault keeps them out, but not of the copies that they already have:

1. In **Settings → Backup and recovery**, press **Make a new kit** or **Change password**. Choose **Someone may have it** or **Someone may know it**, and press **Continue**.
2. Press **Copy everything to a new vault**. The new one needs another master password. The old vault stays as it was.
3. Save the kit of the new vault, and export its backup.
4. y3p then shows **What is left to do**: sync for the new vault, your other devices, and a list of the passwords, passkeys and codes to change on the websites. Change the important ones first. For each website passkey, register a replacement and remove the old passkey on the website. Then tick it off in y3p. For two-factor codes, set them up there again: the old setup keys still make the same codes. An entry is ticked when you save its new password or code on this device, or you tick it yourself.

You don’t have to do it all at once: a notice above your entries leads back to the page. At the end, it offers to stop syncing the old vault, to delete its files in the storage and to remove it from this device.

If a device was stolen, also [remove it from sync](./sync.md#remove-a-device).
