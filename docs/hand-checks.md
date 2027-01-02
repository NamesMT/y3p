# Checks by hand

What no test can see: real keys, real windows of Chrome and Windows, a real camera and a real printer. Checks 1 to 16 are for Windows with Chrome, and check 15 also for a Mac and an Android phone. Check 17 is for an iPhone. Check 18 is for all computers. Those for Firefox are in [firefox.md](./firefox.md#still-to-check-by-hand).

Use invented entries only, except in checks 6 and 7. Write down for each check: passed, or what happened instead, with the versions of Chrome (`chrome://version`) and Windows.

## Before

1. Load y3p as in its [guide](../apps/website/guide/start.md#load-it-from-a-folder), in a **new Chrome profile**, so that nothing of yours can be lost.
2. Do its [first run](../apps/website/guide/start.md#first-run) with the **Normal** kit. Call the vault `Personal`. Write the code down for now, and do not print it: that is check 9.
3. Add a code: **Name** `Test`, **Setup key** `GEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQ`.

## 1. Escape

In the popup, on an ordinary website, with the real keyboard. Each press must close **one** thing, and only the last one the popup.

| Do this | Press Escape: this must happen |
|---|---|
| Open the popup | The popup closes |
| Type `te` in the search | The search is empty. The next Escape closes the popup |
| Press the plus sign, and type nothing | The list is back |
| Press the plus sign, and type a name | **Save your changes?** appears |
| Go on from there | The question closes, and the form still has the name |
| Press Escape again, then **Discard** | The list is back, without a new entry |
| Go to **Passwords**, press the plus sign, then **Generate** | The generator closes, and the form stays |
| In a form for a code, open **Advanced**, then the list under **Algorithm** | The list closes, and the form stays |

## 2. The clipboard

1. In the popup, click on `Test`. It says **Code copied.** Click into the website: the popup closes.
2. Paste into Notepad at once. The code is there.
3. Wait 35 seconds after the copy, and paste again. Nothing comes.
4. Press Windows+V. If the clipboard history is on, the code is still in it. This is a known limit.
5. Copy again, and close all windows of Chrome at once. The code can stay on the clipboard. This is a known limit too.

## 3. Lock with the screen

1. Open the vault, and leave the full page open. Press Windows+L, wait 5 seconds, and sign in again.
2. The full page asks for the master password, and so does the popup.
3. Unlock. In the full page, press **Edit** on `Test`, and change the name without saving. Lock the screen again, sign in, and unlock: y3p offers the unsaved changes. Press **Go on**: the new name is there. Press **Cancel**, then **Discard**.

## 4. Sleep

1. Open the vault. Put the computer to sleep for at least 5 minutes, and wake it up.
2. The vault is locked, in the full page and in the popup.

## 5. A click right after Chrome starts

Best on a slow laptop, and right after Windows has started.

1. Close Chrome completely, start it, and press the y3p button as soon as it is there.
2. The popup opens and asks for the master password. It must not stay empty, and must not say that there is no vault. Note how long it takes.
3. Do it three times.

## 6. The camera, with a real export

Your real codes come into this test vault, so do check 16 at the end.

1. In the full page, press **Import**, **Google Authenticator**, **Start camera**. Chrome asks for the camera. Refuse: y3p says **Chrome has no permission to use the camera**, and how to allow it.
2. Allow it that way, and press **Try again**. The page says **Camera on**, and the light of the camera is on.
3. On the phone, export 4 or more accounts, so that there are two QR codes or more if possible. Show them one after the other. The page counts them, for example **1 of 2 scanned**. Showing one twice adds nothing.
4. After the last one comes the list, and the light of the camera goes off. The number of entries is right.
5. Press **Import**, and compare three codes with the phone. They are the same.
6. Start the camera again, and go to another tab. The light goes off.
7. Press **Add a code**, **Read a QR code**, **Use the camera**, and show the QR code of a website on the phone. It fills the form, and the light goes off.

## 7. A real backup of 2FAS

1. Export one with a password from the phone, as in the [guide](../apps/website/guide/import.md).
2. Open it in y3p with a wrong password. It says **The password is wrong, or the file is damaged.**
3. Open it with the right one. The number of entries is right. What y3p can't take is named with a reason.
4. Import it, and compare three codes.

If the file does not open, keep it, and note what y3p says and the version of 2FAS. Send the file to nobody: it has your keys.

## 8. The save dialog

1. Press **Back up now**, **Export a backup**, **Export encrypted backup**. In the window of Windows, press Cancel. Nothing is said to be saved.
2. Press the button again, and save on the desktop. If Chrome asks about edits, allow it. **Backup saved** appears, with the name of the file, and the file is there and not empty.
3. Do it again. Refuse this time, if Chrome asks. y3p must not say **Backup saved**.
4. Do it again. While the window of Windows is open, press Windows+L, sign in, and save. y3p is locked, and does not say that there is a backup. Delete the empty file, if there is one.
5. Export once more to the end, so that there is a good backup for check 10.

## 9. A printed kit

1. In **Settings**, **Backup and recovery**, press **Make a new kit**. Choose **I just want another one**, then **Continue**.
2. Press **Print kit**. The preview has one page: the number of the kit, a QR code, and the code in 6 groups. Nothing else of the page is on it.
3. Print it on paper. Everything can be read. Go on with **I saved it** and the group from the **paper**.
4. Export a new backup: the one from check 8 opens only with the old kit.

## 10. Restore

1. Make another new Chrome profile, and load y3p there from the same folder.
2. Press **Set up y3p**, **Restore a backup**, **Choose a file**, and take the newest backup.
3. Press **Scan the kit instead**, and hold the printed kit in front of the camera. The backup opens.
4. Type a new master password twice, and press **Restore this vault**. All entries are there, and the codes are the same as in the first profile.
5. In the same way, the backup from check 8 must not open with the new kit, only with the old one.

## 11. The shortcut and the right mouse button

Use a page on which you can sign in, and an invented password entry with the address of that page under **Website**. Never send the form.

1. Click on the page, and press Alt+Shift+F. The account and the password are filled in, and nothing is sent. If Windows changes the keyboard language or nothing happens, note it, and choose other keys at `chrome://extensions/shortcuts`.
2. Lock the vault, and press the keys again. The popup opens, and asks for the master password.
3. In **Settings**, **Filling**, turn on **Fill from the right-click menu**. Chrome may ask for the permission: allow it. Click with the right mouse button into the field for the account, and choose **Fill with y3p**. The popup says **Choose an entry to fill**. Click the entry: both fields are filled. Then open another website with a login, press Alt+Shift+F, and click the entry. It is copied, and y3p asks and says for which website the entry is. Another click on the entry fills nothing. **Fill once** does, and the entry gets no new website.
4. Turn it off again. The item is gone from the menu.

## 12. A screen reader

With Narrator: Control+Windows+Enter turns it on and off. Don't look at the screen, if you can.

1. Open the popup. Narrator says that the vault is locked, and names the field **Master password**. Unlock with the keyboard alone.
2. Press the arrow down. Narrator says the name of the entry. It never says the code by itself.
3. Press Enter. It says **Code copied.**
4. Press the plus sign, type a name, and press **Save** without a setup key. It says what is wrong, and the field has the focus.
5. In the full page, press **Add extra lock** on the entry, and go on to the end. In the list, Narrator now says **Extra lock** with its name. Press Enter there in the popup: it says that the entry has the extra lock, and names the field for the password. Then press **Remove extra lock**.

## 13. Sync between two computers

You need a y3p server or an S3 bucket that both computers reach, with an address that begins with `https://`.

1. Set up sync as the [guide](../apps/website/guide/sync.md) says. Chrome asks whether y3p may reach the address, and names only that one. Press **Deny** first: y3p says what is missing. Then try again, and allow it.
2. Join on the second computer. The code that you added is there.
3. Add an entry on one computer, with the full page open on the other. With a server it appears there within a few seconds, with S3 in about a minute.
4. Turn the network of one computer off, and add an entry. The line says **Offline. Changes stay on this device.** **Settings**, **Sync** still says when the vault was synced the last time, also after a new start of Chrome. Turn the network on again: the entry arrives at once. With a server of your own, stop only the server: now it says **Can’t connect to the server**.
5. At `chrome://extensions`, in the details of y3p, take the access to the address away, and add an entry. The line becomes **Sync is paused**, and its button leads to **Allow access**. That works again.
6. Add an entry in the popup, and close the popup at once. It arrives all the same.
7. Move the vault to another storage or server as the [guide](../apps/website/guide/sync.md#another-storage-or-a-new-key) says. The other computer says **Sync is paused**. Add an entry there, and then follow with the update code: both have everything, and the first computer offers to delete the old files.

## 14. Google Drive and OneDrive

With the shipped build, two computers and one account at each. No test can open their real windows. The words below are for Google Drive: do the same with OneDrive, where the folder is `Apps/y3p`.

1. Set up sync with **Google Drive**. y3p first says what Google sees. Close the window of Google: y3p says **You are not signed in**, and nothing has changed. Then sign in, and allow the files.
2. In Google Drive there is a folder `y3p` with one folder in it, and nothing else is new.
3. Join on the second computer, and do steps 3 and 6 of check 13. If that browser is signed in to another Google account, y3p says so.
4. More than an hour later, open only the popup, change an entry, and close it. It arrives, and no window of Google appeared.
5. Sign out of Google in one browser, and close Chrome. After the next start, the line says **Sync is paused**, no window opens by itself, and **Sign in** repairs it.
6. Take back what you allowed, in the Google account. Both computers say that they need you, and **Sign in** repairs it, with everything still there.
7. Stop syncing on one computer, then on the other with **delete the files**. In Google Drive, the files are in the trash, and the folder of the vault is empty.

8. In the web app, sign in to each service, lock the vault, close the browser and open y3p again. After unlocking, it syncs without a window. More than an hour later, OneDrive still does, and for Google Drive a small window opens after you unlock, and closes by itself. Sign out of Google in that browser: after the next hour the window comes once, then **Sync is paused** stays until you press **Sign in**. Try it in Safari too, which may block the window.

## 15. Unlock with biometrics/passkey

On a Windows computer with Windows Hello, a Mac with Touch ID and an Android phone, each with an invented vault. On Windows, do it once with the passkey in Windows Hello and once in Google Password Manager. Tests only pretend to have a reader.

1. In **Settings**, **Unlocking**, turn on **Unlock with biometrics/passkey**. Cancel the question of the browser once: y3p says **Not turned on**. Then press **Turn on** again and answer it.
2. Lock the vault, and press **Unlock with biometrics/passkey**. It opens. In the extension, do the same in the popup: it stays open while the system asks.
3. On the phone, the keyboard does not open by itself on the lock screen.
4. Open an entry with a website in the full page, press **Add extra lock**, **Continue**, then **Use biometrics/passkey**. The system asks once, and the entry has the extra lock.
5. Copy its password, and answer the question of the system. Paste it into another program at once: it is there. Copy it again: y3p asks again. Cancel the question of the system, then the one of y3p: nothing is copied.
6. In the extension, do step 5 in the popup too: it stays open while the system asks. Then fill the entry into its website from the popup. The question names the website, and after the answer the fields are filled.
7. On the phone, do step 5 in the web app. The keyboard does not open by itself over the question.
8. Change the master password. The lock screen asks for the new one, and the button is gone. The question for the locked entry also asks for the new password only.
9. Turn it on again, then off. The lock screen only asks for the password.

## 16. Update and clean up

1. Replace the files in the folder of y3p with the same ones from the zip, and press the round arrow at `chrome://extensions`. The vault is still there, and asks for the password.
2. Turn **Developer mode** off: y3p is off. Turn it on again: y3p and the vault are back. If y3p stays off, turn it on with its own switch.
3. At the end, delete both test profiles, the backups, the export files, and the printed kits. If your real codes were in them, empty the recycle bin too.

## 17. The web app on an iPhone

Use invented entries, a test account at each provider and an iPhone with Safari 26 or later. Record the versions of iOS and Safari.

1. Open [web.y3p.app](https://web.y3p.app) in Safari. At **Install y3p first**, choose **Share → Add to Home Screen**. Open y3p from its new icon. The notice is gone.
2. Make a vault and save its kit. Press **Add a code**, **Read a QR code**, **Use the camera**. Allow the camera and scan a test code on another screen. Save it and compare the codes on both screens.
3. Press **Export encrypted backup** under **Settings**, **Backup and recovery**. After the download, press **Choose a file** and pick it in Files. Wait for **Backup saved**. You no longer see **This browser can delete this vault.**
4. Return to Safari. The Home Screen vault is absent. Choose **Restore a backup**, select the downloaded file and open it with the kit. Restore the vault and compare the code again.
5. From the Home Screen app, try **Google Drive** and **OneDrive** with separate test vaults. Record where each sign-in opens, whether it returns to y3p and whether you see **Connected**. If it fails, try again in Safari and check that a y3p server or S3 works from the Home Screen.
6. Stop sync and delete the test files, vaults and kits.

## 18. Passkeys on real websites

The pages under [Tests](https://y3p.app/tests/) have our own demo and one of another website, to begin with.

Tests use a website of our own and no real window of a system. Do this on Windows, on a Mac, also with Chrome in full screen, and on Linux with Wayland. Use a test account at each website, with a password as a second way in. Use an invented vault, and close all other password managers.

**The window, once on each system**

1. Open [webauthn.io](https://webauthn.io) and y3p, then press **Register** on the website. The window of y3p opens in front, near the right edge of the browser, and says **Create a passkey?** with `webauthn.io` above it. Press **Create passkey**. The website says that it worked.
2. Open y3p again, and press **Authenticate** on the website. Press **Sign in** in the window.
3. Do it again, but press **Use browser or security key**. The window closes, and the browser asks for a passkey of its own.
4. Do it again, and press **Cancel**. The website says that it failed, and nothing else opens.
5. Without opening y3p, load the website in a new tab and press **Authenticate**. The browser asks. While its question is open, press the y3p button, and write down what happens. Close the question, open y3p once and press **Authenticate**: now y3p asks.
6. Turn on **Enable always-on site access** on the welcome page of a fresh installation. Also try it later under **Settings**, **Filling**. The browser asks for access to all websites. Refuse once: y3p says so, and the switch stays off. Then allow it, load the website again, and sign in without opening y3p first.
7. Lock y3p, and press **Authenticate**. The window asks to unlock, and goes on after that.
8. With **Offer to save logins** on, sign in to a few real websites with invented or spare accounts, also one that asks for the account and the password on two pages, and change a password. The bar asks after each, its **Save** opens y3p with the right values, and nothing asks after a wrong password. Do one with y3p locked.
9. Turn the switch for always-on access off, with sync through a server set up. The browser no longer lists access to all websites, and y3p still syncs.

**The websites**

For each one: create a passkey, sign out, and sign in with it. Then sign in from another browser that syncs the vault. Do it once with and once without **Enable always-on site access**. At last, remove the passkey there.

| Website | Look at this too |
|---|---|
| Google, Microsoft, GitHub | They ask while the page loads: a number appears on the y3p button |
| Amazon, PayPal, eBay, LinkedIn | Nothing asks for the password while the vault is open |
| Apple, at icloud.com | The sign-in is a frame of another website: the window names both. Only in Chrome with the switch on |
| [passkeys.io](https://www.passkeys.io) | Signing in without a user name |
| A WordPress site with a plugin for security keys | y3p stays away, and the security key works |

With the vault open, sign in with an ordinary passkey, also on a site that requires verification, such as GitHub. Check that no password or device prompt appears. Then add the extra lock to the passkey, with a device passkey configured for y3p. Press **Sign in** and verify that the device prompt opens directly. Cancel it and try the password instead. Repeat and approve on the device. Lock the vault during a prompt and check that no sign-in happens.

On a site with related origins, check that the requesting site and the domain of the passkey appear together, including when the vault needs unlocking. Cancel and verify that no sign-in takes place. With **Enable always-on site access** off, the browser handles the request.

On a site that reports renamed accounts or removed passkeys, open the popup on that site. Check that **Review** opens the right entry, **Close** dismisses the report, and neither action changes the passkey.

Write down for each: created, signed in, whether y3p asked for more than the click, whether it shows “y3p” in its list of passkeys, and which message it gave if it refused.
