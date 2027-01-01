# Passkeys for websites

With a passkey, you sign in to a website without a password. The extension can create passkeys, keep them in your vault and sign in with them.

This page is about passkeys for websites. The passkey that [unlocks y3p itself](./start.md#passkey) is another one: your device or your browser keeps it, not the vault.

## Before you start {#before}

A website can ask for a passkey at any moment. y3p notices that in one of two ways:

| | What you do | Where it works |
|---|---|---|
| **One click** | Open y3p on the page, before you press the website’s passkey button | Chrome: in this tab, as long as you stay on the same website. Firefox: only until the page loads again |
| **Automatic** | Select **Enable always-on site access** during setup or later in **Settings → Filling** | On all websites. Reload pages that are already open |

Always-on site access is off at first. When you turn it on, your browser asks for access to all websites. y3p uses that access for passkey requests, domain checks and reports about your passkeys. This also lets the [input field quick button](./fill.md#quick-button) appear automatically if it’s enabled. [What it reads](../privacy.md#websites-screen-and-camera) is in the privacy policy.

If you turn it off, y3p gives the access back. If you [sync](./sync.md) through a server or S3, your browser may then ask for its address again. Allow it, or sync pauses.

## Create a passkey {#create}

1. Sign in to the website and find the passkeys section in your account settings, often under “Security”.
2. On that page, open y3p from the toolbar and unlock your vault. If you enabled always-on site access and your vault is open, you can skip this step.
3. On the website, choose to add a passkey.
4. A small y3p window asks **Create a passkey?** Check the website and account, choose a vault if you have several, and press **Create passkey**.

If the website requires identity verification, Chrome can ask for your [device passkey](./start.md#passkey) directly when you press **Create passkey**. Cancel the device prompt to use your master password or a normal recovery kit. If you just unlocked y3p for this request, that verification also counts.

The passkey is an entry of its own, under **Passwords**. If you also have a password for this account, each of the two entries shows the other under **Same account**.

**Keep another way to sign in,** at least until you have signed in with the passkey once. And [export a new backup](./backup.md#export): older ones don’t have the passkey.

## Sign in {#sign-in}

1. Without always-on site access, press the y3p button in the toolbar first.
2. Press the passkey button on the website.
3. The window of y3p opens. Look at the website, choose the account if there are several, and press **Sign in**.

- **Is your vault already open?** For ordinary requests, pressing **Sign in** is enough. Some websites require identity verification or ask for a secret derived from the passkey. Those requests and entries with the extra lock need fresh verification. In Chrome, if you’ve set up [biometrics or a passkey to unlock y3p](./start.md#passkey), **Sign in** can start that check directly. Cancel the device prompt to use your master password or a normal recovery kit instead. In Firefox, use your master password or a normal kit.
- **Is y3p locked?** The window asks you to unlock it, if one of your vaults has passkeys. Otherwise the browser takes over.
- **Do you want another passkey,** such as one on your phone or on a security key? Press **Use browser or security key**.
- **Does the website refuse the passkey?** Try again, and tick **Confirm it’s you**. Some websites need that. y3p then asks for your master password, your kit or biometrics/passkey.
- **Some websites ask while the page loads,** to offer passkeys in the login field. If y3p is unlocked and has one, a number appears on its button: open y3p and press **Sign in with a passkey**. Without always-on site access, open y3p once on this page, then reopen it and press **Reload page**. In Firefox, this needs that setting.

::: warning y3p never asks for your master password inside a web page
It asks only in its own window, its popup and its full page. If a website shows a box that looks like y3p, type nothing into it.
:::

## With the extra lock {#extra-lock}

A passkey can have the [extra lock](./extra-lock.md) too. y3p then asks each time you sign in with it.

**Check both the password and the passkey.** If they share an imported entry, one lock protects both. If they are separate entries, lock each one. y3p suggests matching entries when the account and website match, but can miss one if the login uses a different address.

## On your other devices {#devices}

[Sync](./sync.md) brings your passkeys to your other devices, like everything in the vault. You can sign in with them wherever the extension runs. The [web app](./web.md) shows them, but can’t sign in to websites with them, so this doesn’t work on a phone yet.

## Remove a passkey {#remove}

**If it’s your only way to sign in, add another one on the website first.**

1. Remove the passkey on the website, in the settings of your account.
2. Move its entry in y3p to the trash.

The trash alone is not enough: the website still accepts this passkey, and somebody with an old copy of your vault could use it.

## One passkey for several domains {#related-origins}

A company may let you use a passkey for `example.com` on `https://shop.example.org`. With always-on site access, y3p checks the public list at `https://example.com/.well-known/webauthn` before offering to create or use that passkey. The list must include the exact address of the requesting site, including any special port.

Check both names in the y3p window before you approve. If you don’t recognize either one, cancel.

This works only on a top-level HTTPS page. In Firefox it also needs the data permissions granted for sync. If the check fails or takes too long, the browser handles the request.

## When a site reports a change {#signals}

Some websites tell the browser when they stop accepting a passkey or change the name on an account. In browsers that support these reports, open y3p on the same site within 15 minutes and unlock the matching vault. Press **Review** to see the entry or **Close** to dismiss the notice. The report alone never renames or deletes anything.

Check the account on the website before removing a passkey. Make sure you have another way to sign in.

## What doesn’t work {#limits}

- **A request that began before you opened y3p.** Close the browser’s window for passkeys, open y3p once, and press the button on the website again.
- **Another address of the same website.** Without always-on site access, going from `example.com` to `login.example.com` needs another click on y3p.
- **A login box from another website inside a page.** This works only in Chrome, only with always-on site access, and only to sign in.
- **A second password manager.** Only one can answer on a page. If y3p says **Another extension handles passkeys here**, turn passkeys off in the other one.
- **Websites that want a certain device.** Some banks and employers refuse passkeys that can be copied, as those in y3p can.
- **Apps outside of the browser,** and pages where extensions may not run, such as the Chrome Web Store.
- **Passkeys from elsewhere.** y3p can take them from [Bitwarden](./import.md#bitwarden) and from [its own JSON file](./import.md#json). For all others, create a new one on the website.

If y3p can’t do something, it leaves the request to the browser. You can then use a passkey that is saved there, on your phone or on a security key.

## What a website learns {#websites-learn}

- **When you create or use a passkey,** the website gets a public key or a signature, and the account id that it chose itself. It never gets the private key. A few websites also ask for a secret made from the passkey, to encrypt something.
- **It can tell that you use y3p.** Each passkey says that it was made by y3p. A website where y3p is active can notice it even without a passkey.
