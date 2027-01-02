# The y3p app

Flutter draws the screens. Kotlin does what Android asks of an app, such as filling in a password, also while Flutter doesn't run. Both call the same Rust library, `crates/y3p-ffi`, which holds the open vaults.

It isn't released yet.

Screenshots and screen recordings are blocked by default. You can allow them under **Advanced**. The Android Autofill prompt always blocks them. When several vaults are locked, choose one in the prompt before typing its password.

## Structure

Keep one Flutter application for phones and computers. Android is the first host. Add `ios/`, `macos/`, `windows/` and `linux/` next to `android/` as each port starts. They share the Dart entry point, dependencies, assets and tests.

| Directory | What belongs here |
| --- | --- |
| `lib/src/app/` | Startup, navigation and the state that pages share through `Shell` |
| `lib/src/features/` | Vaults, entries, backup and recovery, import and export, sync and settings |
| `lib/src/ui/` | Widgets, layouts, typography, icons and translated text shared across features |
| `lib/src/platform/` | The Dart side of host operations, including files, clipboard, biometrics and system settings |
| `lib/src/rust/` | Generated bindings to the Rust runtime |
| `android/` | Android application, services, permissions, packaging and Kotlin bindings |

### Adding a host

1. Implement `host` on the `app.y3p/system` channel. Return `folder` (a private folder excluded from system backups), `deviceName` and a list of `capabilities`. Keep the database location stable across upgrades.
2. Implement the shared file, clipboard and language operations. Advertise only supported optional features from `platform/host.dart`. Check changing conditions such as biometric enrollment when needed. Keep system-specific instructions in `platform/`.
3. When the process starts, give Rust an `HttpBridge` with `setHttpBridge`, or every sync says that the device is offline. Call `networkAvailable` when the network returns, and `screenOff` when the screen locks. Without the latter, don't advertise `screenLock`. Decode pictures, links and files from other apps with `crates/y3p-reader` in an isolated process that can't reach the vaults. `Y3p.kt` and `read/` show how Android does it.
4. Use the available window space to choose layouts. Keep the same vault operations across phone and desktop views. A credential provider must be able to call Rust without starting Flutter.
5. Build the Rust libraries for the same targets as the host and include their notices. Keep host-specific build steps beside the host, as in `android/scripts/`. Run the shared tests and check startup with both a fresh install and an existing vault.

Keep the shared screens here while they serve one application. Extract a Dart package when a second application needs it. Reconsider separate mobile and desktop projects if their dependencies, entry points and release needs diverge enough to justify maintaining both.

## Build

You need Flutter, the Android SDK with the NDK, and for Rust:

```sh
rustup target add aarch64-linux-android x86_64-linux-android armv7-linux-androideabi
cargo install --locked cargo-ndk
```

```sh
flutter build apk --release --target-platform android-arm64  # a phone
flutter build apk --release --target-platform android-x64    # the emulator
(cd android && ./gradlew :app:testDebugUnitTest)             # which fields of a page are a login
```

Set `ORG_GRADLE_PROJECT_y3pTrial=true` for a separate installation called **y3p Trial**. It has its own vaults and leaves **y3p** installed.

After a change of `dart/`, `settings.rs`, `kotlin.rs` or `problem.rs` in `crates/y3p-ffi` or the interface of `crates/y3p-reader`, run `node scripts/bindings.mjs` in the root of the repository.

The texts are in `locals/locales/src/sheets`. The build takes them from there, and stops if one is missing. `node apps/native/scripts/texts.mjs` only checks them.

## Recovery

Under **Backup and recovery**, open **Earlier copies** to compare a saved copy or backup with the open vault. Choose the entries or individual values to bring back. When you replace a recovery kit, keep the old one until you confirm the new one. Older backups still need the kit from the time of export.

If the database is missing or damaged, review what can be recovered before making a new database. y3p keeps damaged files separately. When two states of a vault are available, unlock them and choose which to use. If the other state has entries or values to bring back, you can compare it under **Earlier copies**.

## Sync

Open the menu of an open vault and choose **Sync** to connect it to a y3p server or S3-compatible storage, or choose **Join a synced vault** on the welcome screen to add this device to an existing vault with a pairing code, a server device code, or S3 settings. From **Sync**, you can manage devices, move to another storage or rotate access keys, follow update codes, and review removed entries before sync deletes them locally.

When replacing a compromised master password or recovery kit, **Copy everything to a new vault** creates a vault with fresh keys and tracks the remaining steps locally (locking out lost devices, backing up, syncing, updating websites, stopping sync on the old vault, and removing it).

## Try it out

- This writes a backup with 500 invented entries, and says its password and kit:

  ```sh
  cargo run -p y3p-ffi --example trial-vault -- trial.y3p
  ```

- If the entire emulator closes when the app opens, check the graphics backend. On WSL2 with Android 16, automatic graphics selected Lavapipe and the emulator's render thread stopped with signal 4. Start the stopped emulator with SwiftShader, then attach your device tools to the running emulator. A launcher that passes `-gpu auto` overrides the virtual device's graphics setting.

  ```sh
  emulator -list-avds
  emulator -avd Pixel_9_API_36 -gpu swiftshader -no-snapshot  # substitute your virtual device name
  ```
- y3p fills in and offers to save logins in trusted browsers (verified by package name and release signing certificate, including Chrome 145 or newer, Firefox, Edge, Brave, Vivaldi, Samsung Internet, Opera, DuckDuckGo, Vanadium, Waterfox, Yandex, and HeyTap). In an older browser, a field doesn't say which website it belongs to.
- Chrome asks y3p only after you choose **Autofill using another service** in its settings. It forgets that when the app is stopped by force.
- On Android 14 or newer, y3p also acts as a passkey provider (`CredentialProviderService`). It has the `INTERNET` and `ACCESS_NETWORK_STATE` permissions solely for sync (y3p server and S3-compatible storage) and to fetch `/.well-known/assetlinks.json` over HTTPS (no redirects, cleartext blocked except `localhost`/`127.0.0.1`) to verify native Android apps before signing passkey requests.
