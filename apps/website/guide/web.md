# The web app

[web.y3p.app](https://web.y3p.app) works in Chrome 157, Firefox 151, Safari 26 or later, also offline. It can sync with the [extension](./start.md#choose-an-app). Only the extension can fill in websites or sign in to them with [passkeys](./passkeys.md), and your browser is less likely to delete a vault there. [Who can change the app?](../security.md#who-can-change-the-app) says what else is different.

## Install y3p {#install}

::: warning On an iPhone or iPad, or in Safari on a Mac, install it before you make a vault
In the browser, your vault can be deleted after 7 days without a visit. The installed app has no such limit, but it starts empty.
:::

Open [web.y3p.app](https://web.y3p.app), then:

| Where | How |
|---|---|
| **iPhone or iPad** | Choose **Share → Add to Home Screen** |
| **Safari on a Mac** | Choose **File → Add to Dock** |
| **Other browsers** | Press **Install as PWA** on the first page, or look in the menu of the browser for “Install” or “Add to Home Screen” |

Now open y3p from its new icon, and [create your first vault](./start.md#first-run). If you have one already, [restore a backup](./backup.md#restore) or join a synced vault, [with another device](./sync.md#another-device) or [without one](./sync.md#no-device-left).

If your browser can’t install it, y3p also works in a tab. Then a backup matters even more.

## Keep your vault {#keep-your-vault}

Your browser can delete everything a website saves, for example when space runs low or when you clear your browsing data. Your master password alone can’t bring a vault back.

So y3p shows **This browser can delete this vault** until one of these is true:

- You saved your recovery kit, and y3p checked your [backup](./backup.md#export). In Firefox and Safari, choose the downloaded file again so y3p can check it.
- You [sync](./sync.md), and y3p checked that your saved kit opens the synced copy, or another device has the vault too.

**Is your vault gone?** On the first page, choose [**Restore a backup**](./backup.md#restore). If you synced it, choose **Join a synced vault**, [with another device](./sync.md#another-device) or [without one](./sync.md#no-device-left).

## While you work {#while-you-work}

- Unlock each tab separately.
- Reloading a tab locks it.
- y3p can clear the clipboard only while the tab you copied from is open, and often only when you come back to it.
- When a new version is ready, **Update** saves open forms as drafts and locks your vaults.

## Sync {#sync}

[Sync](./sync.md) works as in the extension, with these differences:

- **A y3p server** allows the web app by default. If you changed `--origins`, include `https://web.y3p.app`.
- **Google Drive and OneDrive** end the sign-in of a web app, see [below](#sign-in-again). On an iPhone, signing in from the Home Screen app may fail. A y3p server or S3 works there without that window.
- **S3-compatible storage** needs this CORS rule on the bucket. You still need your key.

```json
[
  {
    "AllowedOrigins": ["https://web.y3p.app"],
    "AllowedMethods": ["GET", "PUT", "DELETE"],
    "AllowedHeaders": ["authorization", "content-type", "if-match", "if-none-match", "x-amz-content-sha256", "x-amz-date"],
    "ExposeHeaders": ["ETag"],
    "MaxAgeSeconds": 3600
  }
]
```

### Google and Microsoft sign you out {#sign-in-again}

**This is a known limit of the web app.** Google gives a web app a sign-in for about an hour, and Microsoft for about a day. Only an app with its own server can get a longer one from Google, and y3p syncs without one. Locking the vault or closing the app doesn’t sign you out.

When the sign-in has ended:

- **You unlock your vault:** y3p opens a small window of Google or Microsoft to renew the sign-in. It usually closes by itself.
- **That doesn’t work:** sync says **Sync is paused**. Press **Sign in**. This happens if your browser blocks the window, if Google or Microsoft wants to ask you something, or if nothing comes back within 15 seconds. y3p then doesn’t open the window again until you have signed in with that vault open.
- **The vault stays open:** y3p opens no window while you work. Press **Sign in**, or lock and unlock.

Until you are signed in again, changes stay on this device. Nothing is lost.

To avoid this, use the [browser extension](./sync.md), which renews the sign-in by itself, or sync with a y3p server or S3-compatible storage.
