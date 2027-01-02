# Chrome versions

The extension has everything in **Chrome 157 or later**. It also installs in **Chrome 150 to 156**, with these differences:

| In Chrome 150 to 156 | What to do |
|---|---|
| **Copied passwords and codes are not cleared from the clipboard.** Chrome gives the background of an extension no access to the clipboard before version 157. | When the time is over, y3p says that the clipboard could not be cleared. Press **Clear it now**, or copy something else. Filling in a login doesn’t use the clipboard. |
| On an empty page, y3p says that the page did not answer. Later versions ask you to click y3p there first. | Nothing. There is nothing to fill in there. |

Your vault, sync, backups, filling and passkeys work the same.

**Update Chrome if you can.** Old versions no longer get security fixes, and y3p can’t protect you from a hole in the browser.

## Before Chrome 150

Chrome doesn’t install the extension. In Chrome 148, for example, the window for passkeys did not open in our tests.

## How we test

Every release is tested in Chrome 157 and a current one. We ran the same browser tests of the extension in Chrome 150 for version 0.3.0, and only those for copying, filling and passkeys in some versions between. If an old version needs more than a small workaround later, we will raise the limit and say so here.
