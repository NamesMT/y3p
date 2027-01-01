# The extra lock

It is for the entries that matter most, such as your bank and your email. y3p encrypts their secrets once more: password, passkey, setup key, token, recovery codes and notes. It then asks each time before it uses them, even while the vault is open. So whoever finds your vault open can’t read them.

No entry has it until you add it.

## Add it to an entry {#add}

1. Open the entry in the full page, and press **Add extra lock** below it. In the popup of the extension, press **Open full page** first.
2. Read what the lock does and what it can’t undo, and press **Continue**.
3. Type your master password, and press **Add extra lock**. A normal kit works too, and so does [biometrics/passkey](./start.md#passkey) if you have turned that on.

After that:

- **[Export a new backup](./backup.md#export),** and let your other devices [sync](./sync.md). Older files still have the secrets without this lock.
- **Did somebody else have your vault open before?** Then also change the password on the website, and set up its codes there again.
- **If y3p couldn’t lock an earlier copy on this device,** it says so. It offers to delete the copy, unless the vault still opens with the old password or kit.
- **Does the account have a password and a passkey?** One lock protects both if they share an entry. For separate entries, lock each one. y3p offers to [lock both](./passkeys.md#extra-lock) when the account and website match. Check each entry even if there was no suggestion.
- **If you see “A part of this entry is not locked”,** another device saved the entry before it knew of the lock. Press **Lock this part too**.

To end it, press **Remove extra lock** in the same place. y3p asks for that too. Earlier versions of the secrets stay locked.

## When y3p asks {#when}

Each time you show, copy, fill in or change a secret of the entry, also for each code and each time you sign in with its [passkey](./passkeys.md). Your master password, a normal kit or biometrics/passkey opens it. A strict kit is not enough.

- **y3p doesn’t remember your answer.** Only while you edit the entry or look at its earlier versions is one answer enough, until you close them.
- **Before it fills in,** y3p names the entry and the website. Go on only if both are right. The shortcut never fills such an entry at once: it opens the popup, where you click the entry.
- **For many entries at once,** such as in an export without encryption, y3p asks once. That file has the secrets without any lock.
- **It doesn’t ask** when you change the name or the account, or delete the entry. It does ask when you add a website.

## What stays readable {#readable}

While the vault is open: the name, account, icon and websites, when a token expires, and when each secret was changed. Of a passkey, also the website, the account and when it was created. Of recovery codes, how many are used. You need them to find the entry, and y3p to fill it in. So put nothing secret into the name or the account.

## What it doesn’t protect against {#limits}

- **Old files.** Earlier backups and exports, old versions in your storage, and devices that have not synced since still have the secrets without this lock.
- **What somebody has seen before.**
- **An easy master password.** Whoever has your vault open can guess it without limit. The lock is only as strong as [this password](../security.md#master-password).
- **An old password or a normal kit in other hands.** With a file of the vault from that time, it opens these entries too, also later ones. Only [a new vault](./backup.md#someone-may-have-it) helps.
- **Somebody who can use your biometrics/passkey.** On many computers, the PIN of the device is enough.
- **Changes.** Whoever gets into your open vault can’t read these secrets, but can replace or delete them. They could also change the name or the websites. So look closely at what y3p asks.
- **Malware.** It can read what you type, and the secrets when you open the entry.
- **An entry that comes back.** If one device locks an entry and another one deletes it for good, a third one that knew of neither can bring it back without the lock.

If you lose both your master password and your kit, nobody can open these entries either.
