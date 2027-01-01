# Vault compatibility and the roadmap

**Decision for the first release.** Keep format `0x0002` and minimum reader `1`. Freeze the existing encodings, merge rules and meanings in the [specification](../spec/README.md#version-policy). No planned feature requires replacing the file layout. A feature that stores new data still needs a schema, tests and client support before it can ship.

## What each feature needs

The [roadmap](../ROADMAP.md) sets priorities. These are design choices for future work. Only the [field tables](../spec/format.md#known-fields) assign numbers.

| Work | Storage and compatibility |
|---|---|
| Five-word master passwords and a higher minimum | Apply the new policy when choosing a password. Keep the existing normalization and acceptance rules for opening old vaults and strict kits. |
| First release, Chrome installation changes and Firefox submission | Test backup and restore between installations. Browser-specific unlock credentials stay on the device. |
| Release samples, recovery practice, accessibility and device checks, signed builds | Test and distribute existing files. Keep release fixtures separate from generated vectors. |
| Ente Auth, Aegis and Proton Authenticator | Decode in the import worker. Use existing code fields for supported accounts. Report unsupported algorithms, counter-based accounts and skipped metadata before saving. |
| Practice restore, kit checks, automatic backups and an offline reader | Use the encrypted file and recovery rules unchanged. Keep paths, schedules and retention local. Test restore in isolation, without enrolling a device or writing to sync. |
| Sync size warnings and self-hosting guides | Measure the serialized file against the current 4 MiB upload limit. Check provider limits separately. No server schema change. |
| Android, iOS, desktop, Edge, older Chrome and the optional CLI | Reuse the core. Permissions, biometric unlock and terminal approvals stay local. Native autofill can use verified website associations. If explicit app bindings must sync, use a separate items field for app identities. Keep website matching unchanged. Native providers that receive app origins or client data hashes will need [passkey ceremony rules](../spec/passkeys.md) and signing API support beyond the current web origins. The stored RP ID stays the same. |
| Faster codes and shortcut changes | Derive the next code from existing TOTP data. Keep shortcuts local. Prefer local pins. An optional single per entry would sync pins but prevent older clients from copying entries with that field across vaults. If pins sync, write a newer stamped false value to unpin. Absence only means the field has never been set. |
| Recovery codes | Add a secret history and independently merged usage marks as described below. |
| Login capture and update prompts | Use existing password histories and website items. Keep permission choices local. A future restriction on where an existing login may be filled must be enforced by every participating client. |
| Weak or reused passwords, duplicates and expiry reminders | Compute locally from accessible entries. Use existing token expiry. Avoid persistent password fingerprints. |
| FIDO Credential Exchange | Translate supported passwords, TOTP and passkeys at the import/export boundary. Direct transfer is a separate protocol. Check portability, algorithm, counter and extension semantics before accepting a credential. If an unsupported credential needs new semantics, design a new field or require a newer reader. Never reinterpret the current passkey tuple. |
| 1Password, KeePass, custom fields and standalone notes | Reuse existing login data. For a new standalone note type, store the body in a new secret history in 18–255. [Reader 1](../spec/lock.md) counts sealed histories in that range when deciding whether an unfamiliar type is locked. It ignores field 5 for that decision. Store sensitive custom labels and values together in a new secret history. Preserve concurrent versions and resolve conflicts explicitly. Test size and editing costs before promising arbitrary fields or attachments. |
| Independent audit, translations, maintainers, testers and npm packages | No additional vault data. Run the same fixtures through every implementation. |

The [excluded features](../ROADMAP.md#what-we-dont-plan) remain outside the design. In particular, the vault has one shared authority. Separate member rights would require revisiting that model.

## Recovery codes as a compatibility test

Give each issued code a fresh random ID independent of its text. Store pairs of IDs and codes together in a secret history. Record each use as an item keyed by ID with a constant value. Never write an unused item or reset a used one. The items remain readable while the entry has its extra lock, so they reveal usage counts. Keep codes, labels and code-derived identifiers out of them.

Two offline devices can mark different codes without rewriting the whole list or losing one another’s changes. A stale copy cannot undo a mark during ordinary merge. Neither offline use nor restoring an old backup alone can guarantee a code is still valid. The issuing website decides that.

The [merge vectors](../vectors/merge.json) use fields 18 and 258 as examples. Both readers [restore the entry with a test kit](../vectors/restore.json). The [second reader](../tools/second-reader/test/unknown-secrets.test.ts) also checks that the list still needs the extra key and that each used ID matches its code. Before implementing the feature, also specify regeneration, simultaneous replacements, retention of marks for historical lists, copying across vaults and plaintext exchange.

## Rules for the next change

1. **Optional data** can use a fresh field number with an existing merge kind. Secrets must use entry histories in 18–255. Follow [the extension rules](../spec/format.md#10-room-for-later-versions), including the limits on sealed values. A new field can prevent older clients from copying the entry to another vault or bringing it back selectively. Plaintext export must flag omissions. Keep the encrypted original.
2. **Required semantics** need a higher minimum reader when ignoring them would be unsafe. Reader 1 opens a genuine newer local file or backup read-only and skips a newer remote file. An older device can still use its own local copy. Plan device upgrades before relying on a mandatory restriction.
3. **Incompatible framing or algorithms** need a new format version and a tested, lossless upgrade path. Preserve the old reader and the original files until recovery succeeds.

When a reader first recognizes a secret field, update the [backup reminder rules](../spec/merging.md#what-a-backup-lacks) and their implementation. Today the unknown-field rule makes a new secret version important. After recognition the explicit secret list must cover it, even when another version wins a conflict.

For each extension, test both merge orders and stale replay, lock and unlock, encrypted restore, selective recovery, export completeness and cross-vault copying. Check the vectors in Rust and the independent reader. Verify that a client without the feature preserves unknown data or refuses the operation as specified.

At publication, archive synthetic vaults, encrypted backups and both kit types made by the released build, together with expected entries and test credentials. Keep those bytes unchanged. Exercise a mixed-version sync and a restore with each update. Generated vectors test the specification and cannot establish what an actual release wrote.
