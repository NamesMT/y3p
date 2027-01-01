# Import and export

## Import from another app {#apps}

Open **Settings → Import and export → Import from another app**.

- **On a phone,** press the gear at the top, and choose **Import and export** in the list.
- **On a wide screen,** you can also press **Import** beside the search field.
- **In the popup of the extension,** press **Open full page** first.

You see a list before anything is saved. It names what y3p can’t take, such as codes that count uses (HOTP) and those of Steam. Keep the other app for these.

### Google Authenticator {#google-authenticator}

1. On the phone, open its menu, **Transfer accounts**, **Export accounts**. Choose at most 3 accounts at a time: then the QR codes are easier to read.
2. In y3p, choose **Google Authenticator**, then **Start camera**, and allow the camera.
3. Hold the phone in front of the camera, 15 to 25 cm away. If there are several QR codes, show one after the other.

**Is y3p on the same phone?** Take a screenshot of each QR code, if the phone lets you, and press **Open or paste a picture**. Or import on a computer and [sync](./sync.md).

### 2FAS {#2fas}

1. On the phone, open **Settings**, **2FAS Backup**, and export a file, best with a password. Bring it to the device with y3p.
2. In y3p, choose **2FAS**, then **Open the file**. If it has a password, type it and press **Open**.

### authenticator.cc {#authenticator-cc}

1. In that extension, open **Settings**, **Backup**, and download a file. If you have set a password there, take the file with the password.
2. In y3p, choose **authenticator.cc**, then **Open the file**.

A download without a password is usually a text file, which can’t carry hexadecimal keys. If y3p names such entries as left out, set a password in that extension and take the file with the password.

### Bitwarden {#bitwarden}

1. In the web app of Bitwarden, open **Settings**, **Export**. The extension and the desktop app can export too.
2. Choose the format **.json (Encrypted)** and the type **Password protected**, and type a new password for the file.
3. In y3p, choose **Bitwarden**, then **Open the file**. Type the password of the file and press **Open**.

**Account restricted** is the wrong type: only your Bitwarden account can open such a file. y3p also reads **.json** and **.csv**, but these are not encrypted: delete them soon. **.json** is the better of the two: the CSV file has only logins and notes, without passkeys, earlier passwords or the rules for websites. y3p can’t open **.zip**.

JSON brings over passkeys that use ES256 on P-256. The first one stays with its login, even if it has no password. Each further passkey becomes a separate entry. A one-time code also gets its own entry if there is a password or a passkey. Notes come too, and from JSON also earlier passwords. Archived logins are in the list, and not chosen at first.

| In Bitwarden | In y3p |
|---|---|
| Website with the rule **Base domain** | This address and its subdomains |
| **Host**, **Starts with** or **Exact**, or no rule of its own | Only this address. y3p looks at the host, not at the path |
| **Regular expression** or **Never** | Left out |

A website without a rule of its own follows your default in Bitwarden, which is not in the file.

**These stay in Bitwarden:** passkeys that y3p can’t read, custom fields, cards, identities, secure notes, SSH keys, attached files and codes of Steam. The list names each entry that lacks something. It also says if there were folders or collections. Favorites and the question for the master password before an entry opens are not taken either.

**Does an organization share logins with you?** An export of your own vault lacks them. The organization has an export of its own.

### Check your codes {#check-your-codes}

1. Look through the list and press **Import**. The button also says how many codes.
2. Press **Export a backup** and [save the encrypted file](./backup.md#export). Until then, the new codes are only on this device.
3. Open **Codes** and compare some with the other app. Both must show the same at the same time.
4. If nothing was left out, delete the export file and every picture of the QR codes, also from the trash and from a cloud that copied them. Anybody who has them can make your codes.

**Keep the other app**, with its codes in it.

::: warning Is something left out?
Then the export file or a picture may be its only copy. Keep that in a safe place, and delete it only when you no longer need it.
:::

## Passwords from a CSV file {#csv}

**A CSV file is not encrypted.** Anybody who has it can read your passwords. Don’t save it in a folder that is synced or shared.

1. In the other browser or app, export the passwords as CSV. In Chrome, that is at `chrome://password-manager/settings`.
2. In y3p, open [the import](#apps), choose **Passwords (CSV)**, then **Open the file**.
3. Look through the list and press **Import**. The button also says how many entries.
4. Press **Export a backup** and [save the encrypted file](./backup.md#export).
5. Sign in to some websites with the new passwords.
6. If something was left out, copy what you need from the CSV file: it may be the only copy. Then delete the file, also from the recycle bin.

y3p reads the files of Chrome, Edge, Firefox, Safari, 1Password, LastPass, Bitwarden, Dashlane and Proton Pass. For another app, the first line must have these names of columns: `password`, and a name or a website. For Bitwarden, [its JSON file](#bitwarden) is better.

| In y3p | Column in the file |
|---|---|
| Password | `password` |
| Name | `name` or `title` |
| Website | `url` or `website` |
| Account | `username`, or `email` if that is empty |
| Notes | `note`, `notes` or `extra` |
| A code, as an entry of its own | `otpauth`, `totp` or `otpsecret`, with a setup link |

**Nothing else in the file comes over**, such as folders and credit cards. The list warns you of such columns. It also names entries without a password, and websites that y3p can’t take, such as those with `http`.

## A file from y3p {#json}

The JSON file of [**Export without encryption**](#move-out) can come back. Open [the import](#apps), choose **y3p (JSON)**, then **Open the file**. The file is not encrypted: delete it when you no longer need it.

**JSON does not preserve extra locks.** After importing, [add the extra lock](./extra-lock.md) again to each entry that needs it. To keep the locks, restore an encrypted backup instead.

Earlier versions come too, but with the date of the import. What was in the trash is in the list, and not chosen at first.

The file has no kit and no devices. To get a whole vault back, [restore an encrypted backup](./backup.md#restore).

## A single QR code {#qr-code}

- **On a website, with the extension:** open the popup there and press **Scan this page for a QR code**.
- **On paper or another screen:** under **Codes**, press the plus button **Add a code**, then **Read a QR code** and **Use the camera**. From the popup, this opens the full page.
- **On the phone that you are holding:** take a screenshot. Press **Add a code**, **Read a QR code** and **Open a picture**.

Then press **Save**. Delete the screenshot when the code works.

## Move out to another app {#move-out}

::: warning These files are not encrypted
Anybody who gets one can read it. Don’t save it in a folder that is synced or shared. None of them is a backup: only [an encrypted one](./backup.md#export) brings back a vault with its kit and devices.
:::

| Choose | It has | It lacks |
|---|---|---|
| **Everything, as JSON** | Passwords, passkeys, codes, recovery codes, tokens, notes, earlier versions and the trash | The kit, devices and extra locks |
| **Only the passwords, as CSV** | Passwords with names, accounts, websites and notes | Passkeys, codes, recovery codes, tokens, earlier versions and the trash |
| **Only the codes, as setup links** | One `otpauth://` link for each code, with its name and account | Everything else, also notes and websites |

1. Open **Settings → Import and export → Export without encryption**.
2. Choose one of the three, type your master password and press **Continue**.
3. Read what the file will have, and press **Save without encryption**.
4. Open the file in the other app. As soon as everything is there, delete the file, also from the recycle bin.

**The CSV file** is for most password managers and browsers, such as Bitwarden, 1Password, Chrome and Firefox. If the other app asks where the file is from, choose Chrome. An entry with several websites becomes one entry for each.

**The setup links** are text that many authenticator apps can read. **The JSON file** can [come back to y3p](#json), and its [format](../../../spec/export.md) is written down for other programs.
