# Files for the tests

All accounts, names and secrets are invented. One file comes from another project: `authenticator-two-passwords.json`.

- `base32.json`: secrets as people type them. The core reads the same cases.
- `twofas-*.2fas`: written by a script for these tests, from the published source of the 2FAS apps ([Android](https://github.com/twofas/2fas-android/tree/4ad83b2b94967993db55dd36dcb2e258646eb7b6), [iOS](https://github.com/twofas/2fas-ios/tree/60076eafb8b41fff743cd1e5fd87bc534566426f)). No app wrote them. The encryption is from Node.js, not from the crates that read it here.

| File | Like | Password |
|---|---|---|
| `twofas-schema-1.2fas` | iOS, without `tokenType` | |
| `twofas-schema-2.2fas` | Android, most settings `null` | |
| `twofas-schema-3.2fas` | iOS | |
| `twofas-schema-4.2fas` | Android, also with what cannot be imported | |
| `twofas-android-password.2fas` | Schema 4, the same accounts, a salt of 256 bytes | `Café au lait `, with `é` as U+00E9 and a space at the end |
| `twofas-ios-password.2fas` | Schema 3, a salt of 32 bytes | `correct horse` |

A real backup of schema 4 with a password is in [2fas-backup-decryptor](https://github.com/elliotwutingfeng/2fas-backup-decryptor/tree/49b759ad0dad54fe2e896745070fc9bad94f0b9c/test), `encrypted_test.2fas` with the password `example.com`. It is under the GPL, so there is no copy here. `read_file` read it correctly on 2026-12-27.

- `y3p-passkey.json` and `bitwarden-passkey*.json` have the same invented P-256 key (bytes 1 through 32), with the public point only in Bitwarden. The names and types follow [the JSON exporter](https://github.com/bitwarden/sdk-internal/blob/main/crates/bitwarden-exporters/src/json.rs). The encrypted one was made with Node.js and the password `invented`.

## Bitwarden

`bitwarden*` were written by a script for these tests, from the published source of its [clients](https://github.com/bitwarden/clients/tree/bedbaa638f4e44d9e75c8ceb802ac0d495b1bd7c/libs/tools/export-vault-core). That is under the GPL, so nothing is copied from it. No app wrote the files. The encryption is from Node.js, not from the crates that read it here. The two beginning with `bitwarden-password` need `Café au lait `, with `é` as U+00E9 and a space at the end.

| File | What it is |
|---|---|
| `bitwarden.json` | A personal vault with one of every kind of item. One is in the trash, which the clients leave out |
| `bitwarden-organisation.json` | Of an organisation, with a collection |
| `bitwarden-password.json` | The personal vault with a password, PBKDF2 with 100,000 rounds |
| `bitwarden-password-argon2.json` | The same, Argon2id with 16 MiB, 3 passes and 4 lanes |
| `bitwarden-account.json` | For one account only, so nobody else can open it |
| `bitwarden.csv` | The personal vault as CSV, which has only logins and notes |

## authenticator.cc

`authenticator-5*`, `-6*` and `-8*` were written by that app itself: its published [releases](https://github.com/Authenticator-Extension/Authenticator/releases) for Chrome, run in Chrome 120 without a network and with an empty profile. The number is the release. Only the line break at the end of the JSON files was added. Later, one account name was replaced by another of the same length, also in what is encrypted, with the same keys, salts and settings. The two beginning with `bitwarden-password` need `Café au lait `, with `é` as U+00E9 and a space at the end.

| File | What it is |
|---|---|
| `authenticator-8.0.2.txt` | The usual download, one link per line. The app left the website out |
| `authenticator-8.0.2.json` | The download if there is an account of Steam or Battle.net |
| `authenticator-8.0.2-password.json` | The same accounts, version 3 |
| `authenticator-6.3.5-password.json` | The same accounts, version 2. `digits` is a text here |
| `authenticator-5.3.2-password.json` | Version 1. When the password was set, this release encoded the names as in a link and left the website out |

`authenticator-two-passwords.json` is version 3 with two keys, for the passwords `synthetic-password-a` and `synthetic-password-b`. It is `authenticator-v3.json` of [TopOTP](https://github.com/toruticas/TopOTP/tree/8dabdc9295b1345eed593a9ccb88362c69f9c3d8/tests/fixtures), unchanged, under this license:

> MIT License
>
> Copyright (c) 2026 Rafael Mariano
>
> Permission is hereby granted, free of charge, to any person obtaining a copy
> of this software and associated documentation files (the "Software"), to deal
> in the Software without restriction, including without limitation the rights
> to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
> copies of the Software, and to permit persons to whom the Software is
> furnished to do so, subject to the following conditions:
>
> The above copyright notice and this permission notice shall be included in all
> copies or substantial portions of the Software.
>
> THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
> IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
> FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
> AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
> LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
> OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
> SOFTWARE.
