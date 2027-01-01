# Fill in websites

Only the extension can fill in websites. In the web app, copy instead. To sign in without a password, see [Passkeys for websites](./passkeys.md).

## Allow a website {#allow}

An entry has its own websites, and y3p fills it there. On any other website, [it asks first](#new-website). There are two more ways to add one:

- **In the entry:** type the address under **Website** and save. Under **Match**, choose **And subdomains** if it also counts for addresses such as `login.example.com`.
- **In the popup:** copy a code while you are on the website. If y3p asks whether it may fill there, look at the address and press **Allow**.

## Fill in a login {#fill}

| With | Do this |
|---|---|
| **The popup** | Press **Fill on** with the name of the website. |
| **The y3p icon** | Focus a password or verification code field, press the icon beside it and choose an entry in the popup. |
| **The keyboard** | Press <kbd>Alt</kbd>+<kbd>Shift</kbd>+<kbd>F</kbd>. This fills at once if exactly one entry fits and it has no [extra lock](./extra-lock.md). Otherwise the popup opens: type to search, choose with the arrow keys and press Enter. |
| **The right mouse button** | Click into the field and choose **Fill with y3p**. The popup opens: click an entry. |

y3p never sends a form: press the button of the website yourself.

**For the right mouse button**, first turn on **Settings → Filling → Fill from the right-click menu**.

**On Windows**, Alt+Shift can also change the keyboard language. Choose other keys at `chrome://extensions/shortcuts`. In Firefox, look [here](./firefox.md#differences).

### The quick button {#quick-button}

**Show input field quick button** is on by default. Open y3p from the toolbar or press <kbd>Alt</kbd>+<kbd>Shift</kbd>+<kbd>F</kbd> on the page first. The shortcut can also fill a matching entry immediately. To generate a password without filling anything, open y3p from the toolbar.

With [always-on site access](./passkeys.md#before), the button appears automatically. You can change either setting independently during setup or in **Settings → Filling**.

The icon appears beside a focused password or code field on the main page. Press Escape to hide it. Choose the account in the y3p popup even when only one matches. For a single matching entry, the keyboard shortcut above can fill it in one step.

To make a password, select the icon next to a password field, then **Generate a password → Use this password**. Check the website, enter your account name and press **Save**. This creates an entry in the selected vault. It doesn’t change your account on the website. For a field marked as a new password, copy the generated password and paste it into the form.

### On a new website {#new-website}

You opened the popup with the quick button, the keyboard or the right mouse button, and choose an entry that is not for this website yet. Then y3p copies it and asks:

- **Allow and fill** adds the website to the entry. Enter, or a second click on the entry, does the same.
- **Fill once** does not add it. <kbd>Ctrl</kbd>+click on the entry, or <kbd>Ctrl</kbd>+<kbd>Enter</kbd>, does this at once.

**If the entry already belongs to another website, look closely at the address:** this one may be false. y3p then fills only with one of these two buttons.

## Save a login {#save}

Type your account and password on the website. Before you send them, open y3p from the toolbar and press **Save the login on this page**. Check the form and press **Save**.

**To be asked automatically,** turn on [always-on site access](./passkeys.md#before) and **Offer to save logins**, during setup or in **Settings → Filling**. After you sign in, sign up or change a password, a small bar on the page asks whether to save the login. Press **Save**, and y3p opens. Update an entry that you have, or choose **Save as new**.

- **While y3p is locked,** it asks too, as it can’t know then whether the login is saved already. Unlock it to save.
- **Not now** stops the question on this website until you close the browser.
- If you don’t answer within 5 minutes, or a vault gets locked, y3p forgets the login.
- y3p doesn’t ask in private windows, or for a login box that belongs to another website.

**Does the browser ask too?** Turn off saving in the settings of its own password manager.

## Why didn’t it fill? {#why-not}

- **The address is not one of the entry’s websites.** Compare them letter by letter. If you don’t know the address, it may be a false website: don’t allow it.
- **The page has no https.** y3p doesn’t fill there, because others on the network could read it.
- **The login box belongs to another website.** Some pages show one inside of them. y3p doesn’t fill it.
- **y3p found nothing to fill.** It leaves out fields that it is not sure about. Copy instead.
- **It is a page of Chrome itself.** Extensions can’t fill there.
- **Several entries fit, the vault is locked, or the entry has the extra lock.** Then the keys open the popup, where you unlock and choose.

Copying always works, also on a false website. **Look at the address before you paste.**
