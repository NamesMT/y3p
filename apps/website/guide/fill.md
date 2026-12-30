# Fill in websites

Only the extension can fill in websites. In the web app, copy instead.

## Allow a website {#allow}

y3p fills an entry only on its own websites. There are two ways to add one:

- **In the entry:** type the address under **Website** and save. Under **Match**, choose **And subdomains** if it also counts for addresses such as `login.example.com`.
- **In the popup:** copy a code while you are on the website. If y3p asks whether it may fill there, look at the address and press **Allow**.

## Fill in a login {#fill}

| With | Do this |
|---|---|
| **The popup** | Press **Fill on** with the name of the website. |
| **The keyboard** | Press <kbd>Alt</kbd>+<kbd>Shift</kbd>+<kbd>F</kbd>. This fills at once if exactly one entry fits. Otherwise the popup opens. |
| **The right mouse button** | Click into the field and choose **Fill with y3p**. The popup opens, and a click on an entry fills it. If the entry is not for this website, y3p asks first. |

y3p never sends a form: press the button of the website yourself.

**For the right mouse button**, first turn on **Settings → Filling → Fill from the right-click menu**.

**On Windows**, Alt+Shift can also change the keyboard language. Choose other keys at `chrome://extensions/shortcuts`.

## Why didn’t it fill? {#why-not}

- **The address is not one of the entry’s websites.** Compare them letter by letter. If you don’t know the address, it may be a false website: don’t allow it.
- **The page has no https.** y3p doesn’t fill there, because others on the network could read it.
- **The login box belongs to another website.** Some pages show one inside of them. y3p doesn’t fill it.
- **y3p found nothing to fill.** It leaves out fields that it is not sure about. Copy instead.
- **It is a page of Chrome itself.** Extensions can’t fill there.
- **Several entries fit, or the vault is locked.** Then the keys open the popup, where you unlock and choose.

Copying always works, also on a false website. **Look at the address before you paste.**
