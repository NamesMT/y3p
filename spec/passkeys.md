# Passkeys of websites

> **Format version `0x0002`.** [README.md](README.md) says how it can change.

What a client calculates with the passkey of a website: a new one, a sign-in and an export. How it is stored is in format.md, section 8 ("Passkeys of websites"), and how it is locked in lock.md. In this text, "field 17" is the secret part of the entry and "field 257" the readable one.

The website checks the results by [WebAuthn Level 3](https://www.w3.org/TR/webauthn-3/), so nothing here is free to choose, except where the text says so. y3p is the authenticator and does a part of what is the client's there. This version creates and uses only passkeys with ES256: ECDSA with P-256 and SHA-256.

## 1. What goes in

This table is for a request of a web page, with which the client makes the client data. “Requests from Android” below says what is different in the two others. A **request** has:

| Part | Value |
|---|---|
| RP ID | Text: the domain that the passkey is for |
| Challenge | 1 to 1,024 bytes, from the website |
| Origin | Of the page or frame that asks. **It comes from the browser**, never from the page |
| Top origin | Only if the page or frame is inside of a page of another origin: the origin of the outermost one, from the browser. It can be the same as the origin, if something else is between the two |
| Prf inputs | None, or one or two byte strings of any length, also empty |
| Open vault verifies | Whether the client takes the open vault for the verification of the user (“Who is there”). False if not given |
| Backed up | Only for a sign-in. The client has checked that a recoverable backup or synced copy includes this passkey. False if unknown. The website has no say in this |

A request is **valid** if all of this is true, and gives `InvalidValue` otherwise:

1. The challenge has 1 to 1,024 bytes.
2. The origin and the top origin, if there is one, are `scheme://host` or `scheme://host:port`, and nothing else:
   - The host is one or more parts with `.` between them. Each part has at least one character, and only `a` to `z`, `0` to `9`, `-` and `_`.
   - The scheme is `https`. It is `http` only for the hosts `localhost` and `127.0.0.1`.
   - The port is a number from 1 to 65,535 without a zero in front, and not 443 with `https` or 80 with `http`.
3. The RP ID has at most 253 bytes. It is the same as the host of the origin, or it has a `.` inside and the host ends in `.` and the RP ID.
4. The last part of the RP ID does not consist of digits alone and is not `0x` followed by zero or more hexadecimal digits. This excludes IP addresses even when written as `127.0.0.0x1`.

An origin that a browser reports in another form, such as one with an IPv6 address, is refused. The client then leaves the request to the browser.

**A public suffix is not checked here**, because that needs the Public Suffix List. The client does that before, by the rule for value 1 in format.md, section 8 ("Website addresses"): if the RP ID is not the host itself, `https://` and the RP ID must cover `https://` and the host. Otherwise `someone.github.io` could ask for a passkey of `github.io`.

### Related origins

For a top-level HTTPS request outside the ordinary RP scope, the client may explicitly authorize this one origin and RP ID together. Before doing so it must validate the exact origin, including its port, against the RP’s [WebAuthn related origins list](https://www.w3.org/TR/webauthn-3/#sctn-validating-related-origins). Both hosts must have a registrable domain. The client takes the origin from the browser, shows both domains for approval and never accepts the authorization from the page.

Only in this case does the core omit the suffix relationship in rule 3. It still checks the RP ID and origin syntax and rejects a top origin. The RP ID identifies the passkey as usual. The client data contains the actual requesting origin. No authorization is saved in the vault.

### Requests from Android

Android asks the client for passkeys in two more ways. Each is a kind of its own: a request is of exactly one kind and has only the parts of that kind. All other parts, and what this text does not say, are as above. If Android gives the origin of a browser but no hash, the request is that of a web page.

**A native app** has no origin of the web. In place of the origin and the top origin, the request has the **certificate**: the SHA-256 of the signing certificate of the app, 32 bytes, from Android. The origin is made from it, in base64url without `=`:

```text
android:apk-key-hash:CERTIFICATE
```

- In place of rules 2 and 3 above, the RP ID has to be a host in the form of rule 2, with at most 253 bytes and a `.` inside. Rules 1 and 4 stay.
- **The client has checked before that the website names this app:** that the [Digital Asset Links](https://developers.google.com/digital-asset-links/v1/statements) of `https://` and the RP ID have a statement for the package name and a certificate of the app, with the relation `delegate_permission/common.get_login_creds`. [Android leaves that to whoever has the passkeys](https://developer.android.com/identity/sign-in/credential-provider). The core cannot check it, as with related origins: without it, every app could ask for the passkeys of every website.

**A browser** makes the client data itself and gives only their hash. In place of the challenge and the top origin, the request has the **client data hash**: 32 bytes, from the browser. The core cannot see what they are the hash of.

- It always has an origin too, and that says for which website the browser asks. The client takes both only from a browser that it knows by package name and certificate. From any other app, a hash counts for nothing: the request is that of a native app.
- **The client takes one final `/` away from the origin**, also if there is no hash, before it compares the origin with anything or gives it to the core: [Chrome](https://chromium.googlesource.com/chromium/src/+/main/net/android/gurl_utils.cc) gives `https://example.com/`. Any other form is refused, as above.
- Rules 2 to 4 stay, and so does “Related origins”. Whether there is a top origin is not known here.

### Who is there

- **User present:** the client asks for nothing here without a click or key of the user for this very request, in a window that no page can reach. The core cannot check that.
- **User verified** is true in two cases:
  - The user has given the master password, the recovery kit or the passkey of the device (lock.md, section 1) for this very request, and the client therefore has the lock key. The client uses it for one request and wipes it.
  - The request says that the **open vault verifies**. The user has unlocked this vault at some time before, and now only approves the request. The core takes the word of the client for that.

The second case is a choice for convenience. WebAuthn means a check of the user for each request, so a website that requires one learns less than it asked for: whoever uses the computer while the vault is open can sign in. That person can already read and use every password there that has no extra lock. The client says it for each request, except where the website discourages verification and wants no prf results.

**It never opens anything that is sealed.** A passkey with the extra lock needs the lock key, whatever the request says. So the extra lock is the way to be asked each time.

## 2. Client data

```text
{"type":"T","challenge":"C","origin":"O","crossOrigin":false}
{"type":"T","challenge":"C","origin":"O","crossOrigin":true,"topOrigin":"P"}
```

The second form is for a request of a web page with a top origin, `P`. `T` is `webauthn.create` for a new passkey and `webauthn.get` for a sign-in. `C` is the challenge in base64url without `=`. `O` is the origin, for a native app the one of section 1. There are no spaces and no other names. Because of the rules above, nothing in it has to be escaped. The **client data** are the bytes of this text.

For a native app, some add its package name as `androidPackageName`. WebAuthn does not know that name and Android does not ask for it, so it is left out.

**For a browser on Android** there are no client data: it has its own. Where the website gets them below, the result is empty, and wherever their SHA-256 is needed, it is the client data hash of the request. The client sets `clientDataJSON` to this empty value in its answer, and the browser puts its own there.

## 3. Authenticator data

| Bytes | Field |
|---|---|
| 32 | SHA-256 of the RP ID |
| 1 | Flags |
| 4 | Counter |
| 111, only for a new passkey | The rest of this table |
| 16 | AAGUID: `cf4e3769075a4d16a3fb676737ed010a`. It says "y3p", is the same for everybody and never changes |
| 2 | Length of the credential id: `0010` |
| 16 | Credential id |
| 77 | Public key, below |

| Flag | Value | When |
|---|---|---|
| User present | `01` | Always |
| User verified | `04` | Only as section 1 says |
| Can be backed up | `08` | Always. A website can refuse a passkey for which this changes |
| Is backed up | `10` | Only on a sign-in with a confirmed backup, as in section 1 |
| Has a new passkey | `40` | Only for a new passkey |

The other three are never set. A new passkey has flags `49` or `4d`. At creation no other copy has been confirmed yet. A sign-in has `09` or `0d`, or `19` or `1d` when backed up. [WebAuthn section 6.1.3](https://www.w3.org/TR/webauthn-3/#sctn-credential-backup) distinguishes permission to back up a passkey from its current backup state.

**Counter:** 0 if the last part of field 17 is 0, and for every new passkey. If it is 1: the seconds since 1970-01-01, rounded down, at most 2^32−1. Only a passkey from another app has that, because the website has seen a counter that is not 0. It would refuse a smaller one, and devices that do not know of each other cannot count together.

**Public key:** with `x` and `y` of the point as 32 bytes each:

```text
a5 01 02 03 26 20 01 21 58 20 x 22 58 20 y
```

## 4. A new passkey

The user handle has 1 to 64 bytes, and the two names are any text. All three come from the website.

Checks, first failure wins:

1. A lock key for another vault: `WrongPlace`.
2. The vault takes no edits: `ReadOnly` (merging.md, section 6, check 1).
3. The request is not valid, or the user handle has another length: `InvalidValue`.
4. There are prf inputs, and the user is not verified: `Locked`.
5. The random bytes: `RandomFailed`.
6. The checks 3, 5 and 6 of merging.md, section 6 for a new entry of type 2, with the values that the client adds and the passkey. So a name over 1 KiB gives `TooLarge`.
7. The ticks: `ClockExhausted`.

These are taken in this order from the random source:

| Bytes | Use |
|---|---|
| 16 | Credential id |
| 32 | Private key `d`, most significant byte first. If `d` is 0 or not less than the order of the curve, take 32 new ones. After 8 such tries: `RandomFailed` |
| 32 | Prf secret |
| 16 | Id of the entry |

Then the client writes a new entry, as in merging.md, section 6, with the values that it adds, field 17 `[1, credential id, RP ID, user handle, d, prf secret, 0]` and field 257 `[1, credential id, RP ID, user handle, user name, display name, now]`. **It saves the vault before the website gets an answer.** Otherwise the website could know a passkey that nobody has.

A new passkey never replaces another one, also not for the same user handle.

The website gets the credential id, the client data, and

- the **attestation object**: the CBOR `a3 63"fmt" 64"none" 67"attStmt" a0 68"authData" b`, where `b` is the authenticator data as a CBOR byte string. Text in quotes is ASCII. There is no attestation, so nothing is signed;
- the public key once more as `SubjectPublicKeyInfo` in DER, for a client whose browser offers it on its own: `3059301306072a8648ce3d020106082a8648ce3d03010703420004 x y`;
- the prf results (section 6). The website is told that prf works for this passkey, whether or not it gave inputs.

## 5. Signing in

Checks, first failure wins. They work in a vault that takes no edits, too, because nothing changes.

1. A lock key for another vault: `WrongPlace`.
2. The request is not valid: `InvalidValue`.
3. There is no such entry, or it is in the trash: `NotFound`.
4. Its type is not 2: `NotAllowedForType`.
5. It has neither a version in field 17 nor field 257: `NotFound`. It has only one of the two: `InvalidContents`.
6. The RP ID of the request is not the one in field 257: `NotFound`.
7. The algorithm in field 257 is not 1: `NeedsNewerVersion`.
8. There is no lock key and the current version of field 17 is sealed, or there are prf inputs and the user is not verified: `Locked`.
9. The current version of field 17 is sealed and does not open: the errors of lock.md, section 3.
10. The value has not the form of format.md, section 8, or the two fields do not fit each other: `InvalidContents`.
11. The private key is 0 or not less than the order of the curve: `InvalidContents`.
12. The 32 random bytes for the signature: `RandomFailed`.

Step 10 makes the RP ID, the credential id and the user handle those that were sealed together with the private key. So nobody who can only change field 257 gets a signature for another website.

```text
signed message = authenticator data || SHA-256(client data), or the client data hash
signature      = ECDSA(private key, SHA-256(signed message), k)
```

**`k`** is that of RFC 6979, section 3.2 with HMAC-SHA-256, and with the 32 random bytes as the additional data `k'` of its section 3.6: they come after `bits2octets(h1)` in steps d and f. With the same random bytes, the signature is the same. It is safe with a bad random source, and gives less away than one without random bytes if somebody can disturb the computer. `s` stays as it comes out, also if it is more than half of the order.

**The signature** is DER: `30 L 02 Lr r 02 Ls s`. Each number has the fewest bytes that hold it, with a zero byte in front if its first bit is 1. Before it leaves the core, it is checked with the public key of the private key. If it is wrong, the computer has made a mistake: `Damaged`, and it is wiped, because it could give the private key away.

The website gets the credential id, the client data, the authenticator data, the signature, the user handle, and the prf results. An empty user handle is given as none.

## 6. Prf

The `prf` extension gives the website secret bytes that belong to the passkey, for example to encrypt something. For each input:

```text
salt   = SHA-256("WebAuthn PRF" || 00 || input)
result = HMAC-SHA-256(key: prf secret, message: salt)
```

- Only for a user who is verified. The standard has another secret for the other case, which websites never get.
- Nothing in the authenticator data says that prf was used.
- If the passkey has no prf secret, there are no results, and no error. That is so for one from an app that did not give it away.

## 7. Bringing one in, and taking one out

**A new entry can get a passkey from another app** (merging.md, section 6, "A new entry"). In check 5 there, an ES256 key that is 0 or not less than the order of the curve gives `InvalidValue` too. A reader accepts such a key in a file.

**The private key and the prf secret leave the core only for the unencrypted export** (export.md). That needs an approval of the user like a change of the password (merging.md, section 6, "Vault-wide edits"), also if no entry is locked, and one is enough for all entries of an export. It works in a vault that takes no edits. An approval for another vault gives `WrongPlace`. Then, for each entry on its own:

1. There is no such entry: `NotFound`. One in the trash is exported too.
2. The steps 4, 5, 7, 9, 10 and 11 of section 5.

The private key is given as PKCS#8 in DER, in the form that WebCrypto writes:

```text
308187020100301306072a8648ce3d020106082a8648ce3d030107046d306b0201010420 d a14403420004 x y
```
