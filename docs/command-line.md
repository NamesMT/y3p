# The command line: a plan

Nothing of this is built. It is what we want from a command line for y3p, and what we learned from those of others in December 2026, mostly from their documentation. The [roadmap](../ROADMAP.md) says when: after the desktop apps, because it needs one.

## The idea

A small program that asks the desktop app for one code at a time. **It never gets the key of a vault, the master password or a 2FA secret,** and it keeps nothing. The app holds the open vault, asks you, and makes the code.

A program of its own, without the app, would have to open a synced copy or a backup and ask for the master password. That would be a second place that handles your key, so we don't start with it.

## The first version

| Command | What it does |
|---|---|
| `y3p list` | Names of the entries, never a secret or a code |
| `y3p code <name>` | Prints the current code, for scripts and for whoever wants to see it |
| `y3p copy <name>` | Copies the code, says only “Copied”, and clears it after a short time. This is the one to recommend to people |
| `y3p lock` | Locks the vaults in the app |

- **Off at first.** You turn it on in the desktop app, and it works only while the vault is open there.
- **The app asks you for each terminal,** and says which program wants what. The permission ends after some minutes without use, after some hours in any case, and when the vault locks.
- **One entry, or none:** if a name fits several entries, it lists them and gives no code.
- **For scripts:** `--json`, with codes as text so that zeros at the start stay, and the time when the code ends. Results go to stdout, and everything else to stderr. It has clear exit codes, and `--no-input` fails instead of asking.
- **Entries with the [extra lock](../spec/lock.md)** ask each time, whatever the terminal may do.

### Not in it

| | Why |
|---|---|
| The master password as an option or an environment variable | Other programs can see it, and it lands in the history of the shell or in logs |
| Printing passwords or 2FA secrets | A code ends after seconds. A secret in a log or a chat works until you change it |
| An export | One command could take everything |
| Adding and changing entries | More that can go wrong, and the app does it well |
| A package on npm | See [below](#how-it-is-shipped) |

## Printing a code

A password that is *typed* as part of a command is the bigger problem: the shell saves it. What a command *prints* is normally not in that history, but it stays in the window of the terminal, and scheduled jobs, build servers and recorders may save it. For a code that has ended, this hardly matters.

With an AI agent, everything that a command prints becomes part of the conversation, and usually goes to the provider of the AI.

## AI agents

- An agent sees only the entries that you chose for it, and its access ends on a date.
- The app asks you for each code, and keeps a list of what was read, when and by which agent.
- An agent with the password and the code of the same account has both factors. That needs a separate yes, with this reason beside it.

## What it can't do

A harmful program that runs as you may still use a command line that you have allowed, or imitate the terminal. Asking and short permissions make that harder and don't prevent it. The guide has to say so.

## How it is shipped

As signed programs in our releases, with proof of the code they come from. In April 2026, somebody put a harmful version of [Bitwarden's command line](https://socket.dev/blog/bitwarden-cli-compromised) on npm for about 90 minutes. It stole the credentials of developers. Bitwarden found no harm to stored vaults.

## What others do

| Program | What we noticed |
|---|---|
| [Ente](https://ente.com/help/cli/auth) | The closest to ours: shows a code by name, lists codes without their values, finds them by website, works offline, makes encrypted backups. It can't add or change codes |
| [1Password](https://www.1password.dev/cli/biometric-security) | Asks the desktop app. Each terminal and account needs its own yes, which ends after 10 minutes without use and after 12 hours in any case |
| [Proton Pass](https://protonpass.github.io/pass-cli/) | An agent has [a token of its own](https://github.com/protonpass/pass-cli/blob/HEAD/docs/public/docs/commands/agent.md) that ends, for chosen vaults. It must give a reason to read an entry, and the owner can see it later |
| [Bitwarden](https://bitwarden.com/help/cli/) | Can do nearly everything. You carry the session key from command to command yourself. A separate project, still a preview, gives agents [single logins after a yes](https://github.com/bitwarden/agent-access) |
| [rbw](https://github.com/doy/rbw) | For Bitwarden, by others: a process in the background keeps the key, because carrying it was too difficult. Locks after an hour |
| [Dashlane](https://cli.dashlane.com) | Only reads the vault. Saves the master password at first, encrypted with a key in the key store of the system |
| [KeePassXC](https://github.com/keepassxreboot/keepassxc/blob/develop/docs/man/keepassxc-cli.1.adoc) | Opens the file itself. Clears the clipboard after 10 seconds |
| [ykman](https://docs.yubico.com/software/yubikey/tools/ykman/OATH_Commands.html) | The secrets stay on the YubiKey, which can want a touch for each code |
| [totp-cli](https://github.com/yitsushi/totp-cli), [cotp](https://github.com/replydev/cotp), [OTPClient](https://github.com/paolostivanin/OTPClient) | Encrypted files of their own. The author of totp-cli [refused the password as an option](https://github.com/yitsushi/totp-cli/issues/63) |
| [2fa](https://github.com/rsc/2fa), [gauth](https://github.com/pcarrier/gauth) | Very small. The secrets are in a plain text file, unless you encrypt that of gauth yourself |

**Ente in more detail,** from [its code](https://github.com/ente/ente/tree/16f002b1c703df6248cc91bc4dd27223fd57d373/rust/apps/cli/src), which we read but didn't run. After one login, the master key, the recovery key and the login are in an encrypted file, and the key to that file is in the key store of the system. We found no further question before it shows a code or [exports all secrets as plain text](https://ente.com/help/cli/auth), though the key store may ask. That suits backups at night, when nobody is there to say yes. We want another balance: no stored key, and a yes from you.

Hiding secrets in the output of other programs, as 1Password and Proton Pass do, helps against accidents only: 1Password calls it [best effort](https://releases.1password.com/developers/cli/2.30.3/).

The [Command Line Interface Guidelines](https://clig.dev/) are a good start for everything else, and also advise against secrets in options and environment variables.

## Still open

- How the app makes sure who is asking, on each system. 1Password checks the signature on macOS and a group of its own on Linux.
- Whether scripts may ever get passwords, for example handed to one program without printing them.
- How long a permission lasts, and how soon the clipboard is cleared.
- What works over SSH, where no app can ask.
