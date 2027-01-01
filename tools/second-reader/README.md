# Second reader

A second implementation of the vault format of y3p, in TypeScript, written from [`spec/`](../../spec/README.md) alone. It shows whether the spec is complete: where it differs from the first implementation, the spec is unclear or one of the two has a mistake. So change it only from the text of the spec, and never after the Rust code.

Only for tests. Never use it with a real vault: it does not run in constant time, clears no secrets from memory, and takes its random values from the caller.

Node 26 runs the files directly.

```sh
pnpm -F @local/second-reader test         # all vectors, and the crossing command
pnpm -F @local/second-reader test:types
pnpm -F @local/second-reader lint
```

## Files

| File | Spec |
|---|---|
| `src/bytes.ts` | format.md, section 1 |
| `src/crypto.ts` | format.md, section 2 |
| `src/file.ts` | format.md, sections 3, 5 and 6 |
| `src/slots.ts` | format.md, section 4, and lock.md, section 1 |
| `src/cbor.ts` | format.md, section 7 |
| `src/shapes.ts`, `src/body.ts` | format.md, sections 8 and 9 |
| `src/nfkc.ts`, `src/unicode-18.ts` | codes.md, section 1 |
| `src/kit.ts` | codes.md, sections 2 and 3 |
| `src/pairing.ts` | codes.md, section 4 |
| `src/local-secret.ts` | codes.md, section 5 |
| `src/totp.ts` | codes.md, section 6, and lock.md, section 5 |
| `src/site-passkey.ts` | format.md, section 8: "Passkeys of websites" |
| `src/recovery-codes.ts` | format.md, section 8: "Recovery codes of websites" |
| `src/ceremony.ts` | passkeys.md, sections 2 to 7. Verifies each signature with Node and writes the other results independently |
| `src/passkey.ts` | codes.md, section 7, and lock.md, section 2 |
| `src/lock.ts` | lock.md, sections 3 to 7 |
| `src/fields.ts` | merging.md, sections 1, 3 and 6, and lock.md, section 3 |
| `src/merge.ts` | merging.md, sections 4 and 5 |
| `src/clock.ts` | merging.md, section 2 |
| `src/edit.ts` | merging.md, section 6, and lock.md, sections 4 and 8 |
| `src/vault.ts` | merging.md, section 7: "The saved vault", and writing its next file |
| `src/round.ts` | merging.md, sections 7 and 8 |
| `src/upload.ts` | merging.md, sections 9 and 14, and what comes before a pairing code (codes.md, section 4) |
| `src/join.ts` | format.md, section 6: "Finding the key among several files", and merging.md, section 10 |
| `src/compare.ts` | merging.md, section 12, and lock.md, section 6 |
| `src/copy.ts` | merging.md, section 13, and lock.md, section 7 |
| `src/split.ts` | merging.md, section 7: step 1 of `split(common)` |
| `src/cross.ts` | The crossing command, below |

A number in a comment beside a check is its step in the spec. Left out: what only a client does, such as asking the user, keeping earlier copies and waiting for storage. `sealCopy` in `src/lock.ts` seals an entry in one earlier copy. It has no vectors: its tests, and those of the unknown secrets of format.md, section 8, are in `test/unknown-secrets.test.ts`. `test/recovery-codes.test.ts` has more about the recovery codes of websites than the vectors.

`test/vectors.test.ts` has one test for each file in `vectors/`. It fails for a new file, and for a case with a field that it does not use. `src/cases.ts` has the areas that begin with an open vault, because the crossing command does these too.

For `change_password` and `new_kit`, the cases assume the credential was checked. When they omit `lock_key`, the reader takes the lock key of format.md, section 12. An entry edit gets a key only if the input gives one.

`src/unicode-18.ts` is made from the data files of Unicode 18.0.0, because Node 26 has those of Unicode 17. To make it again, put `UnicodeData.txt`, `CompositionExclusions.txt` and `NormalizationTest.txt` from <https://www.unicode.org/Public/18.0.0/ucd/> in a folder. The script also checks the result with all lines of `NormalizationTest.txt`. This data has its own license, which must stay with it: [LICENSE-UNICODE](LICENSE-UNICODE).

```sh
node scripts/make-unicode.ts <folder>
```

## Crossing test

Two implementations get the same input, and must write the same bytes. The other half is `crates/y3p-vectors/tests/cross.rs`: it makes 200 random cases, 20 of them wrong, and 3 with a password, gives them to this command and to the Rust core, and compares the results. Then both merge the files that the other one wrote. It also makes random devices, below. It is part of `pnpm run rust:check`.

```sh
node tools/second-reader/src/cross.ts <in.json> <out.json>
```

All bytes are lower-case hex, and a sequence is a decimal string, as in the vectors. Long values are always one string, never parts.

**Input:** `{"cases": [...]}`. Each case has:

| Field | Value |
|---|---|
| `name` | Any text. It comes back in the output |
| `a`, `b` | Two whole vault files |
| `key` | `{"vault_key": bytes(32)}`, or `{"password": text, "secret_key": bytes(16)}`. The same for both files. The password is what a user typed, before codes.md, section 1 |
| `device_id`, `sequence`, `file_salt`, `nonce` | For the header of the new file |
| `notes` | Optional: the CBOR of the notes (body key 5) for the new file. Without it, the notes of `a` are written unchanged |

**What happens in each case.** The first failure is the result:

1. Open `a` without an expected place ("Opening one file" in format.md, section 6), and read its contents. With `password`, the vault key comes from slot 1 of the file. A minimum reader version above 1, if the contents are right: `ReadOnly`.
2. Open `b` in the same way. The vault id of `a` is expected, and any device id. If slot 1 of `b` gives another vault key than that of `a`: `Damaged`. A minimum reader version above 1: `NeedsNewerVersion`, without reading its contents.
3. Merge the shared contents of `b` into those of `a` (merging.md, section 5), and join the slots (section 4).
4. Write the file with the vault id of `a`, minimum reader version 1, the merged contents, the notes and the joined slots (format.md, section 5).
5. Read the new file back, with all checks. For example, notes that name `device_id` as another device give `InvalidContents`.

This is not a round of merging.md, section 7: nobody raises the clock, remembers files, looks for copies or ignores removed devices. So the notes come from the input.

**Output:** `{"cases": [...]}`, in the order of the input. Each case has its `name` and either

| Field | Value |
|---|---|
| `file` | The whole new file |
| `contents` | The CBOR of its body, with the notes |

or `error`, with a name from the table in `spec/README.md`. If the input itself has another form than this, the command stops with exit code 1 and writes nothing.

```json
{ "cases": [{ "name": "example", "file": "593350560002...", "contents": "a501..." }, { "name": "changed", "error": "Damaged" }] }
```

### Devices

`crates/y3p-vectors/tests/cross/devices.rs` makes random devices of one vault, which edit, sync, upload, export, restore, compare, remove each other, get copied, go back to an older disk and leave their storage. Storage loses, damages and forges files. The core does each step, and goes on with its result. The command gets all steps, and must give the same results.

**Input:** `steps`, a list of `{"area": ..., "input": ...}`. Each is a case of an area with an open vault, as in [`vectors/README.md`](../../vectors/README.md), with these differences:

- Files are not in parts. Each `file` is a name in the object `files` beside `steps`, which has its bytes.
- `seal` has the 32 bytes of the file salt and the 24 of the nonce for the file that the device saves then.
- An `edit` step also takes `lock` and `unlock`, with `lock_key` and `nonces` as in `lock.json`.
- In `edit`, `lock` and `compare`, `spare_nonces: true` allows unused nonces. Otherwise they are an input error. Too few give `RandomFailed`.

**Output:** `steps`, with what `expect` would have. With `seal`, a step that can save something also has `saved`, in the form of `input.vault`: `device_id`, `mark`, `removed`, `last_finished` or `null`, and `file` if it is a new one.
