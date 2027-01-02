# Sync

Your devices share a vault through a place that you choose. Each one has the whole vault.

**Lost a device?** [Remove it](#remove-a-device). **No device left?** [Get your vault back](#no-device-left).

::: warning Sync is not a backup
What you delete goes everywhere, and a storage can lose files. Keep a [recovery kit and a backup file](./backup.md) too.
:::

## Choose where to sync {#where}

| Place | What you need | If you lose all devices, you need your kit and |
|---|---|---|
| **A y3p server** | An invite from its owner, or [your own server](../server.md) | A device code from its owner |
| **S3-compatible storage** | A bucket, and a key that can reach only this bucket | Its address, region, bucket and folder, and a key |
| **Google Drive** | A Google account | The same account |
| **OneDrive** | A Microsoft account | The same account |

For S3, write these settings down now, and keep them away from your devices.

Whoever runs the place can’t read your vault. They can see when and from where you sync, how many devices you have, and how large the files are.

**With the web app,** look at [what is different there](./web.md#sync) first: S3 needs a CORS rule, and signing in to Google or Microsoft may fail on an iPhone. A y3p that you built yourself offers Google Drive and OneDrive only with client ids of your own.

## Connect your first device {#first-device}

1. Open **Settings → Sync** and press **Set up sync**.
2. Choose the place, press **Continue** and fill in what it asks for.
3. Press **Connect**. If Chrome asks whether y3p may reach the address, allow it. For Google Drive or OneDrive, the button is **Connect Google Drive** or **Connect OneDrive**: sign in, and let y3p use its own files there.
4. Wait for **Connected**. Only then has y3p uploaded the vault and read it back.

Each vault is synced separately.

## Add another device {#another-device}

**On the first device**

1. Press **Add another device**, or later **Settings → Sync → Add a device**.
2. Send the **Pairing code** to yourself, or save it as a file.
3. Leave the **pairing password** on the screen. **Never send it**, not even to yourself.

**On the new device**

1. Press **Join a synced vault** on the first page, or in **Settings → Manage vaults**.
2. Choose **With another device**. Enter the code and the pairing password, and press **Continue**.
3. Check the address or account that y3p shows: go on only if you know it. Type the master password of the vault and press **Join**.

**A code of a y3p server** works once, for 10 minutes. **A code for S3 does not end by itself**, and it has the key of your storage: delete the message or file when you are done. **A code for Google Drive or OneDrive** has no login: the new device signs in to the same account.

## Check that it works {#check}

y3p syncs while the vault is unlocked and y3p is visible, not in a background tab. Wait until the line under the name of the vault begins with **Synced**. If that line is a button, press it: y3p needs you.

**Settings → Sync** says when the vault was synced last, and why if it doesn’t work now. Until it works again, your changes stay on this device.

**After a new master password or kit,** your other devices ask for the new one. Until you type it there, the old one still opens the vault on that device.

**If two devices have the same name,** rename one in **Settings → Sync**. This also happens after you copied a computer or its browser profile. If you copied nothing and added no device, somebody else may have your vault: [remove that device](#remove-a-device).

**A new password, kit or device that is not from you?** Somebody else may have one of your devices. [Remove each one](#remove-a-device) that you don’t know or don’t have any more, set another master password at once, and read [what else to do](./backup.md#someone-may-have-it).

## No device left? {#no-device-left}

You need the **newest recovery kit** of the vault. A normal kit opens it alone. **A strict kit also needs the current master password**, but an older strict kit works too. The password without a kit is not enough.

1. Have ready what the [table above](#where) says for your storage. For a y3p server, ask its owner for the [device code](../server.md#commands) when you are at step 3: it works once, for 10 minutes.
2. [Install y3p](./start.md) on a new device. On the first page, press **Join a synced vault**.
3. Choose **With the recovery kit** and press **Continue**. Choose where the vault is, fill in what y3p asks for or sign in, and press **Continue** again.
4. Type the **Kit code** and press **Join**. With a strict kit, y3p then asks for the master password too.
5. If you forgot the master password, lock the vault and press **Use a recovery kit code** on the lock screen. After a normal kit, y3p asks for a new password.
6. [Remove the lost device](#remove-a-device).

You can also [restore a backup](./backup.md#restore), with the kit from its time.

## Remove a lost or stolen device {#remove-a-device}

::: warning Removing it does not delete what it has
Whoever has it can try to guess your master password without limit. Change your important passwords on their websites, and set up the two-factor codes there again.
:::

1. On another device, open **Settings → Sync → Devices**. Press **Remove** beside the lost one.
2. Choose **It is lost or stolen** and press **Remove**.
3. End its access to your storage, as below. Until then, it can still change or delete the files there, and whoever opens the vault on it can read what is new.
4. If somebody may know your master password, or the vault was open on the device, [copy everything to a new vault](./backup.md#someone-may-have-it).

| Place | What to do |
|---|---|
| **A y3p server** | Nothing more: its access has ended. If a thief removed your devices first, the owner can [end all access](../server.md#commands). Then [connect each of your devices again](../server.md#connect-a-device-again), with your kit. |
| **S3-compatible storage** | Make a new key there and [give it to y3p](#another-storage-or-a-new-key). Delete the old key at once. |
| **Google Drive, OneDrive** | Sign the device out in your [Google](https://myaccount.google.com/device-activity) or [Microsoft](https://account.microsoft.com/devices) account and change the password there. Or [move the vault](#another-storage-or-a-new-key) to a y3p server or S3. |

## Google Drive and OneDrive {#google-drive-and-onedrive}

y3p makes the folder **y3p** in Google Drive, or **Apps/y3p** in OneDrive. It can’t see your other files. Don’t rename or move the folder, or what is in it.

**If y3p asks you to sign in again,** press **Sign in**. This can happen after you signed out there in this browser. In the web app, expect it about an hour after you signed in to Google, and about a day after you signed in to Microsoft. The extension renews the login by itself.

**If the folder is in the trash there,** y3p says **The vault is not there any more**. Your entries are still on this device. Export a backup, restore the folder, then press **Try again**.

**After a new master password,** Google and Microsoft can keep earlier versions of the files for a while. These open with the old password. If somebody knows it and can get into that account, change your important passwords on their websites too.

## Another storage, or a new key {#another-storage-or-a-new-key}

On one device, open **Settings → Sync → Move or change access** and choose:

- **Another storage or server:** y3p reads the old place once more and moves everything. In S3, choose a folder without files of this vault. If the old place is gone for good, [stop syncing](#stop) here and set up sync at the new one.
- **Another key for the same storage** (S3): make the new key first. Delete the old one when all your devices have the new one, or at once if somebody else can have it.
- **The same server has another address:** do this on each device.

After a move or a new key, bring your other devices along:

1. On the first device, choose **Give another device an update code** under **Move or change access**. A y3p server needs one code for each device.
2. On the other device, choose **I have an update code** in the same place. Read the password of the code from the first screen, and **never send it**.
3. For S3, delete the message with the code: it has the key of your storage.

Until a device has followed, what you save on it stays there, and comes along later. If one was stolen before it moved, [remove it](#remove-a-device), and end its access to the old place too. When all devices have moved, y3p offers **Delete the old files**.

## Stop syncing {#stop}

Open **Settings → Sync → Stop syncing**. Every device keeps the vault that it has.

- **Only on this device:** your other devices go on.
- **On all devices** (y3p server): nobody gets in any more, but the encrypted files stay there.
- **On all devices, and delete the files:** export a backup first. With S3, Google Drive or OneDrive, first stop syncing on your other devices, or they can upload the vault again. In Google Drive and OneDrive, the files go to the trash.

If no device uses Google Drive or OneDrive any more, take back what you allowed, at [Google](https://myaccount.google.com/connections) or [Microsoft](https://account.live.com/consent/Manage). Do that last: it ends sync on all your devices.
