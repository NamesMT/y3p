# Privacy policy of y3p

Last changed on 2 January 2027.

y3p is a vault for passwords, passkeys and two-factor codes. **We get none of your data.** There is no account and no advertising, and y3p has no server that all users share. By default there are no analytics and no crash reports: this version can’t send any.

## What y3p stores on your computer

- **Your vault:** passwords, passkeys for websites, setup keys of two-factor codes, tokens, account names, websites, notes, and the names of your vault and devices. A passkey also has the website, the account name and id that the website gave it, and the time when it was created. The vault is always encrypted, with a key that your master password or recovery kit opens. We have neither, so nobody can get your vault back without them.
- **What is not encrypted:** your settings, whether a vault has any passkeys for websites, a secret key of each vault, which opens nothing without your master password, technical details such as random ids, counts and the times of the last save, export and sync and of when you last typed your master password, the address of your storage, and the name of a vault if you choose to show it while it is locked.
- **If you unlock y3p with biometrics or a passkey:** this passkey is another one than those for websites. Your browser makes a passkey, and asks for your fingerprint, face or PIN. y3p keeps the keys of the vault, encrypted with secrets that only this passkey gives. y3p never sees your fingerprint or face. Whoever keeps the passkey, such as Google, Apple or Microsoft, may copy it to your account there, under the name “y3p” and the number of the vault. It opens nothing without what is on this device.
- **While a vault is open,** its key is in the memory of the browser, until the vault locks. The key for entries with the extra lock is there only while you use them.

## What leaves your computer

**Nothing, unless you set up sync, save a file yourself, or use y3p on a website.** When you fill in a login or use a passkey, that website gets what it needs to sign you in: see [Websites, screen and camera](#websites-screen-and-camera).

With sync, y3p sends the encrypted vault to the one place that you choose: a y3p server, S3-compatible storage, your Google Drive, or your OneDrive. Whoever runs that place can't read the vault. They can see your internet (IP) address, when you sync, how many devices you have, and how large the files are. The start of each file is not encrypted: it has random ids, how often each device has saved, whether there is a normal recovery kit, and about when the password or kit last changed. Their own privacy policy applies to that.

Files that you export are saved where you choose. A backup is encrypted. An **export without encryption** is not: y3p makes one only after a warning and your master password, and anybody who gets the file can read everything in it. Keep your recovery kit safe: a normal one opens your vault without your password. Pairing and update codes for S3-compatible storage contain the key of that storage, protected by the password that y3p shows with them.

## Firefox

What this policy says about Chrome also holds for Firefox, except for what follows.

When you connect your first storage for sync, Firefox asks whether y3p may collect “authentication information” and “personally identifying information”. It calls everything that leaves the browser so. For sync, y3p sends only what the section above says, and only to the storage that you chose. We get none of it. When no vault syncs any more, y3p gives this permission back.

Firefox keeps downloaded backups in your downloads unless you move or delete them.

Chrome isolates the reader for imported files and pictures in a sandbox. Firefox ignores that sandbox. The reader disables its own access to the network, browser storage and other workers before reading your input. This gives less protection if the reader is compromised.

## Google Drive

Only if you choose it for sync:

- You sign in on a page of Google. y3p never sees your Google password. It gets a login that ends after an hour. This is only in the memory of Chrome, and y3p asks Google for a new one while you use sync.
- y3p asks only for the files that it makes itself (`drive.file`). It can't see your other files. It makes a folder “y3p” with the encrypted files of your devices, and reads, changes and deletes only these.
- It also reads the email address and the id of your Google account, to show you where the vault is and to notice another account. Both are saved encrypted with your vault, and they are in the pairing and update codes that you make.
- All of this goes only between your computer and Google. We get none of it.

**To end it:** choose **Stop syncing** in y3p, which can also move the files into the trash of Google Drive. You can delete the folder “y3p” there yourself too. What is in the trash stays until you empty it or Google does. Then take back what you allowed in your Google account, under [third-party apps and services](https://myaccount.google.com/connections). That ends it for all your devices.

y3p’s use of information received from Google APIs adheres to the [Google API Services User Data Policy](https://developers.google.com/terms/api-services-user-data-policy), including the Limited Use requirements.

## OneDrive

Only if you choose it for sync:

- You sign in on a page of Microsoft. y3p never sees your Microsoft password. It gets a login that ends after about an hour, is only in the memory of Chrome, and is renewed while you use sync.
- y3p asks only for a folder of its own (`Files.ReadWrite.AppFolder`), which is `Apps/y3p`. It can't see your other files.
- Microsoft also says who signed in. y3p keeps the id and the name of the account, which is usually an email address, for the same two reasons, also encrypted, and they are in your pairing and update codes too.
- All of this goes only between your computer and Microsoft. We get none of it.

**To end it:** choose **Stop syncing** in y3p, which can also delete the files, or delete the folder `Apps/y3p` in OneDrive yourself. Deleted files stay in the recycle bin of OneDrive until you empty it or Microsoft does. If you remove y3p from Chrome, that folder stays until you delete it. Then take back what you allowed in your [Microsoft account](https://account.live.com/consent/Manage). That ends it for all your devices.

## Websites, screen and camera

- **Input field quick button:** this is on by default for pages where you invoke y3p. With always-on site access, it runs automatically. You can turn it off separately under **Settings → Filling**. A local script checks the type, labels and attributes of the focused field to show the icon. It does not read what you type. Clicking the icon opens y3p. The browser keeps the tab, website origin, field type and a random reference in session storage for the popup to collect.
- **Saving logins:** with **Enable always-on site access** and **Offer to save logins** on, y3p reads the account and password that you type when you sign in, sign up or change a password, and asks whether to save them. Without always-on access, it reads them only after you press **Save the login on this page**. Until you answer, they are only in the memory of the browser, for at most 5 minutes, also while your vault is locked. They are never sent anywhere. Once you choose to save, they are encrypted in your vault. If you press **Not now**, y3p remembers the website in memory until you close the browser. It does not ask in private windows or in parts of a page that belong to another website. You can turn this off under **Settings → Filling**.
- **Filling in websites:** y3p checks what it can fill when you open its popup or use its shortcut or right-click item there. It reads the address, to find the entries that fit, and the login fields, to fill the one that you chose. It adds the website to an entry only if you agree.
- **Passkeys for websites:** when you open y3p on a page, or on every page if you turned on **Enable always-on site access**, y3p notices when the website asks for a passkey. It reads the request, the address and any passkey reports the site gives the browser. A request that waits is only in the memory of the browser, at the longest until you close it. y3p keeps no browsing history.
- **A passkey for another domain:** with **Enable always-on site access** on, a website can ask for a passkey belonging to another domain. Before showing a prompt, even with a locked vault, y3p checks that domain’s public list at `https://<domain>/.well-known/webauthn`. The domain sees your IP address and the time of the request. y3p sends no cookies, referring page, account details or vault data. In Firefox this check also needs the data permissions granted for sync.
- **Passkey reports:** websites can report changed account names and which passkeys they accept. y3p keeps up to 16 reports in browser session memory, outside the encrypted vault. They can include the site address, account names, account ID and passkey IDs. Reports stop appearing after 15 minutes. y3p discards expired reports the next time it reads them or receives another, or when the browser session ends. They never sync or change your entries.
- **What a website gets:** when you create or use a passkey, a public key or a signature, the account id that it chose itself, and the information that you use y3p. If it asks for that, also a secret made from the passkey, for encryption. It never gets the private key. Where y3p is active, a website can also find out that you use y3p, and by asking for a passkey, whether you may have one for it.
- **Screen:** if you press **Scan this page for a QR code**, y3p takes one picture of the visible page, looks for a code in it on your computer, and throws the picture away.
- **Camera:** it is used only after you press a button for it. The pictures are read on your computer and never saved.
- **Clipboard:** y3p writes to it what you copy, and clears it after the time that you set, while Chrome runs. It reads from it only what you paste into y3p, such as a picture of a QR code.

## The web app

Cloudflare serves the files of [web.y3p.app](https://web.y3p.app) and of the website [y3p.app](https://y3p.app). Like any web host, it sees your internet (IP) address when your browser asks for those files. The app has no analytics or crash reports. You don’t need a y3p account.

Your browser keeps the app files for offline use. It stores the same encrypted vault and the same unencrypted details listed above for Chrome, separately from the extension. The key of an open vault stays in the memory of its tab. Reloading locks it.

Sync goes directly to the storage you choose. No server of ours sits in between. The sections above on Google Drive and OneDrive describe the same access and files for both apps. The web app also saves the login on your device, encrypted with the key of your vault, so that you stay signed in after you lock the vault or close the app. It is deleted when it ends and y3p next needs it, when you stop syncing there, or when you remove the vault. A login of Google ends after about an hour. Microsoft also gives the web app one that renews it for up to a day. After that, when you unlock a vault, a small window of Google or Microsoft opens to renew it, or you sign in again. The login that Google gives stays in the history of your browser too. It reaches only the files of y3p.

The web app can’t read other tabs, fill in websites or sign in to them with passkeys. Camera pictures stay on your device. It can clear the clipboard only while the tab stays open.

Clearing the site’s data deletes your local vaults and settings. Keep a backup and recovery kit elsewhere. Files you exported or synced stay where you put them.

## Sharing

We don't sell, share or use your data, because we never get it. Our use of what Chrome gives y3p adheres to the [Chrome Web Store User Data Policy](https://developer.chrome.com/docs/webstore/program-policies/user-data-faq), including the Limited Use requirements.

## Deleting your data

If you remove a vault, it stays encrypted under **Removed vaults** until you choose **Delete for good**. Then only your settings and the numbers of deleted vaults are left. If you remove y3p from Chrome, everything it has on this computer is deleted. Files that you exported, and those in your storage, stay until you delete them there. **Stop syncing** can delete those in the storage.

## Changes and questions

If this policy changes, the new text and its date are here before the new version of y3p comes out. For questions, [open an issue on GitHub](https://github.com/NamesMT/y3p/issues), or use the contact address on the page of y3p in the Chrome Web Store. Issues are public, so never put a password, code or file of yours there.
