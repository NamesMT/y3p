# Storage and server

Where the files of a vault are kept, and how a client and a server talk. What the files mean is in [format.md](./format.md), and when a client reads and writes them in [merging.md](./merging.md), sections 7 to 10.

Nothing here is needed to keep a vault secret or whole. Storage can lie, lose files and give old ones: a client trusts only what it can open.

Hex is always lower case. Base64url is that of RFC 4648, section 5, without `=`, and unused bits at the end are zero.

## 1. Names

```text
<folder>/<vault id>/devices/<device id>.y3p     the file of one device
<folder>/<vault id>/objects/<anything>          for later versions
```

The vault id is 32 hex digits, the device id 16. The folder can be empty, and then its `/` is missing too.

- A client uses a name from a list only if it is exactly one that it would make itself.
- Every other name below `<folder>/<vault id>/` is an **unknown object**. It is counted and never read, moved or reported as damaged. It is deleted only together with the whole vault, after a warning (format.md, section 10). Our server deletes all of a vault at once. So a client looks at `objects` in the list before it asks for that, and does not ask while there are any that it does not know.
- A file is at most 4 MiB = 4,194,304 bytes. A client stops a download after one byte more.

**Folder:** parts joined with `/`, without one at the start or end. A part is 1 to 100 of the characters `A-Z a-z 0-9 . _ -`, and not `.` or `..`. All of it is at most 500 characters.

## 2. Addresses

An address is that of the service, for example `https://sync.example` or `https://example.org/y3p`.

- `https`. Only for the hosts `localhost` and `127.0.0.1` also `http`
- No user name, password, query or fragment
- A path is made of parts like those of a folder. A `/` at the end is left out

A client checks the address that it really sends to, after its own reading of the text. It follows no redirect.

## 3. Our server

### Rules for all requests

- The path begins after that of the address. Requests and answers are JSON in UTF-8 with the type `application/json`, but files are `application/octet-stream`.
- `token` and `code` are 32 random bytes in base64url, 43 characters. The device makes them. `vault` and `device` are hex.
- A token is sent as `Authorization: Bearer <token>`. It belongs to one device in one vault.
- A server ignores nothing in a request that it does not know: an unknown key in a body or address gives 400, and so do another type of the body and a body where none belongs. Unknown headers are the exception: proxies add some. A client ignores unknown keys in answers. New requests are named in `features`.
- Times are whole milliseconds since 1970. Every answer has `Cache-Control: no-store`.
- One connection has one request. What is no HTTP/1 at all gets an answer without a word, or none.
- Every answer has `Vary: Origin`. Requests without `Origin` or from a Chrome or Firefox extension (`chrome-extension://` followed by 32 letters a–p or `moz-extension://` followed by a hyphenated UUID) work without CORS. For a web app, the server compares the whole origin with each one the owner allows (by default only `https://web.y3p.app`). A missing match or repeated origin gives 403 before any other check.
- An allowed origin gets `Access-Control-Allow-Origin` with that origin and `Access-Control-Expose-Headers: ETag, Retry-After, Date`, also on errors. Credentials are never allowed. Its `OPTIONS` on a known path gives 204 without a token, with `Access-Control-Allow-Methods` for that path and `Access-Control-Allow-Headers` for the headers it takes (`Authorization` for a token, `Content-Type` for a body and both conditions for files). The browser may remember that for 2 hours.
- Every change checks the token or code, the device, the limits and the expected file in the transaction that makes the change.

### Errors

An error is `{"error": "<word>"}`. The first that applies counts, from top to bottom.

| Status | Word | When |
|---|---|---|
| 403 | `origin` | The origin is not allowed |
| 404 | `notFound` | No such request |
| 405 | `method` | The path exists, but not with this method |
| 429 | `busy` | A limit of time. `Retry-After` has the seconds |
| 401 | `unauthorized` | The token is missing, wrong or ended |
| 413 | `tooLarge` | The body is over 4 MiB for a file, or 4 KiB for JSON |
| 400 | `invalid` | The body, the path or a header has another form than this section says, or a file does not begin as section 3, "Files", says |
| 404 | `notFound` | The vault of the path is not that of the token, or there is no such device or file |
| 403 | `code` | Only for `join`: the code is unknown, used, ended or for another device. It never says which |
| 409 | `objects` | The server refuses to delete a vault with objects of a later version |
| 409 | `taken` | The device id is used or was removed, the vault id is used, or the token or code is used for something else |
| 403 | `notYours` | Writing or deleting a file that only its own device can |
| 428 | `condition` | A condition is needed and missing |
| 412 | `changed` | The stored file is not the expected one. `ETag` has the hash of the one that is there, if there is one |
| 507 | `full` | A limit of space or number. A file that is not larger than the one before is always taken |
| 503 | `unavailable` | The server cannot save |

### Requests without a token

**`GET /v1/info`** gives `{"name": "y3p", "version": "<text>", "features": [], "time": <time>}`. A client that gets anything else at this address says that there is no y3p server. It asks this before it sends a code or token to an address that somebody typed.

**`POST /v1/join`**

| Key | |
|---|---|
| `code` | |
| `device` | The id that this device will have in the vault |
| `token` | |
| `vault` | With an invite only |

It gives `{"vault": "<vault id>"}`.

- An **invite** makes a new person with this vault and this first device. It ends after 7 days.
- A **device code** adds this device to its vault. It ends after 10 minutes. `vault` with a device code, or none with an invite, gives 400 if the code could be used.
- A code works once. A `join` that was refused does not use it up.

### Requests with a token

| Request | Body | Answer |
|---|---|---|
| `POST /v1/vaults` | `{"vault", "device", "token"}` | `{}`. Another vault for the same person, with its first device and that one's token |
| `GET /v1/vaults/<vault>` | | The list, below |
| `GET /v1/vaults/<vault>/changes?after=<cursor>` | | `{"cursor"}`, as soon as it is another one than `after`, at the latest after 25 seconds |
| `POST /v1/vaults/<vault>/device-codes` | `{"code"}`, and `"device"` if only this id can use it | `{"ends": <time>}` |
| `POST /v1/vaults/<vault>/devices` | `{"device", "token"}` | `{}`. Adds this device again, under a new id (merging.md, section 7, "Copied devices"). The old id and token stay |
| `DELETE /v1/vaults/<vault>/devices/<device>` | | `{"ended": ["<device id>", ...]}` |
| `DELETE /v1/vaults/<vault>/devices` | | The same for all devices but the one that asks. The unused codes of that one end too |
| `DELETE /v1/vaults/<vault>` | `{"confirm": "<vault id>"}` | `{}`. Everything of the vault goes. The vault id can be used again |

**The list**

```json
{
  "cursor": "<text>",
  "time": 1798531200000,
  "devices": [{ "device": "a1a2a3a4a5a6a7a8", "addedBy": null, "added": 1798531200000, "seen": 1798531200000 }],
  "files": [{ "device": "a1a2a3a4a5a6a7a8", "size": 1234, "time": 1798531200000, "hash": "<SHA-256 in base64url>" }],
  "objects": 0
}
```

`devices` are those with access, `files` all stored ones. Both ascend by device id. `addedBy` is the device whose code or request added this one, or `null`. `seen` is the time of its last request, in steps of an hour. The cursor is text that only the server understands. It changes with every change of the devices or files, but not with `seen`. An unknown one is answered at once.

`objects` counts the objects of later versions. A server may refuse to delete a vault with any such objects (`409 objects`) unless the request explicitly confirms their deletion. Version 1 has no such confirmation.

**Codes.** A device has at most one unused code without `device`, and one for each `device`. A new one ends the one before. An unused code is remembered for a day after its end, but of those that a newer one replaced only the last 20 of each device. The owner of the server also has at most one unused code for each vault without `device`, and one for each `device`. These do not count for the limit of unused codes, and no such limit stops the owner: otherwise a stolen device could.

**Ending access** ends the token of a device, its waiting requests and its unused codes. Its file stays. Its id is used up: nobody can register it again. Only a device that ended its own access can come back with its id, by a code for exactly this id or one from the command line, and with a new token. If another device ends its access after that, its id is used up too. A token that was ever used is never taken again.

A device whose access has ended already is no error: `ended` has only those that had access until this request. Whoever it added keeps the access.

**Vaults that a removed device made** stay, with their devices: nobody but these may delete them. But from then on they count apart, together with all that was made from them: they have the limits of a person once more, for all of them. So a stolen device cannot use up what the person has. This holds for every device that a request ends or finds, also if its access had ended before, and for all devices but the one that asks when a vault is deleted. It does not hold for a device that stored no file. A vault that the user knows can count apart too, if a removed device made it. If a stolen device has used up those limits, it cannot get larger, and only the owner of the server can help.

**The owner of the server** can do these beside the running server, and what waits notices it within seconds:

- Make a code for a device of a vault, as in "Codes" and "Limits". If asked, the same step first ends the access of all its devices and all its unused codes. No device asks then, so the ids of all are used up, and all vaults that they made count apart.
- Let a vault that counts apart count with the others again. From then on it counts as if an invite had made it. What was made from it stays as it is.
- Delete a vault, as a device can but with no device that asks, or a person with all vaults.
- Change the limits. They count after the next start.

**A backup of the server that is put back** brings no access back that ended since. A device has access afterwards only if its token gives access in the backup and in the database that is replaced. All others that have it in the backup lose it as if they had ended it themselves. Every token and id that is used up in one of the two stays used up, and unused codes end. If the replaced database is missing or cannot be read, nobody has access.

**A device that has stored no file** one day after it was added loses its access, as if it had ended that itself.

**A vault** without files goes with the access of its last device, and a person with the last vault.

### The same request again

A client saves what it sends before it sends it, and sends the same again if the answer was lost. `join`, `vaults`, `devices` and `device-codes` then give the first answer again, if every value is the same and what the first request made still exists. This also holds after the code ended. A code or token with any other value gives the error of the table. What was removed is never made again: `join` gives 403 then, and the others 409. For `device-codes`, a code that was used or whose time is over still counts as there, but not one that a newer one replaced. A code that is remembered no more counts as a new one. The server compares with what is there now, and not with who asked first.

### Files

**`GET /v1/vaults/<vault>/files/<device>`** gives the bytes. `ETag` is the hash in `"`.

**`PUT /v1/vaults/<vault>/files/<device>`** needs exactly one of these headers. None or both give 428, and one with another form or twice 400:

- `If-None-Match: *`: there is no file
- `If-Match: "<hash>"`: this one is stored

The body begins with the header of a vault file of any version: `Y3PV`, and then this vault's id and this device's id at their places (format.md, section 3). The server looks at nothing else in it. It gives `{"hash": "<hash>"}`, also in `ETag`. If the stored file already has the hash of the body, the answer is the same, whatever the condition says.

**`DELETE /v1/vaults/<vault>/files/<device>`** needs `If-Match`. A device deletes its own file, and those of devices without access.

### Limits

The owner can change these. The last two times of a request cannot be less than 30 seconds, because waiting for a change takes 25.

| What | Limit |
|---|---|
| Devices with access, for each vault | 16. A code from the command line works also above that |
| Unused codes, for each vault | 4 |
| Used-up ids, for each vault | 1,000. After that, no device can be added, except with a code from the command line. Access can always end |
| Vaults, for each person | 8 |
| Files, for each person | 256 MiB together |
| Requests, for each token | 120 a minute |
| Requests with a wrong token, for each network address | 60 a minute. After that, also one with a right token gets 429, unless the server remembers that token from the last day |
| Tries of `join` and lookups of tokens that it does not remember, together at the same time | 8 for each network address, 64 in all. One more gives 429 |
| Files on their way in or out | 4 for each token, 8 for each person, 32 in all. One more gives 429 |
| Connections | 512 in all, and 64 for each network address that is not that of a proxy |
| Tries of `join`, for each network address | 10 a minute. For IPv6, the first 64 bits count |
| Waiting requests | 2 for each token, 64 for each person, 256 in all. One more ends the oldest of that token, which gets the cursor that it has, or gives 429 |
| One request | 10 seconds for the headers, 30 seconds without progress, 2 minutes in all. Then the connection ends without an answer |

## 4. S3-compatible storage

The settings are those of a pairing code (codes.md, section 4). The names of section 1 are the keys of the objects.

**Style of the address.** With path style, the path is `/<bucket>/<key>`, after that of the address. Without, the bucket and a `.` come before the host. A bucket name is 3 to 63 of `a-z 0-9 . -`, begins and ends with a letter or digit, and has no `..`. Without path style it has no `.`. The list is asked of the bucket itself: the path has no `/` after the bucket, and is `/` if nothing else is left of it. The region is 1 to 50 of `A-Z a-z 0-9 -`.

| Operation | Request |
|---|---|
| List | `GET` of the bucket with `list-type=2`, `prefix`, `max-keys=1000` and `encoding-type=url`, and with `continuation-token` for further pages |
| Find vaults | The same with `prefix=<folder>/` and `delimiter=/` |
| Read, write, delete | `GET`, `PUT`, `DELETE` of the object |

**Signature.** AWS Signature Version 4 in the header `Authorization`, service `s3`. Signed are `host`, `x-amz-date`, `x-amz-content-sha256` with the real hash of the body, and `if-match` or `if-none-match` if they are sent. Path and query are encoded once: every byte except `A-Z a-z 0-9 - . _ ~`, and `/` in the path. `vectors/sync.json` has examples.

**Lists.** The files are listed with the prefix `<folder>/<vault id>/devices/`, all others with `<folder>/<vault id>/`, but only to count them when the files are deleted. A client reads:

- `IsTruncated`, `NextContinuationToken`
- of each `Contents`: `Key`, `Size`, `ETag`
- of each `CommonPrefixes`: `Prefix`

Keys and prefixes are URL-encoded, if the answer has `EncodingType` with `url`. A list of files with more than 1,000 names, more than 100 pages, or a page that was there already is an error. The last page has `IsTruncated` with `false` or not at all, and no token. Every other has `true` and a token. Anything else is an error too. So is XML with a document type, with other references than the five predefined and the numeric ones, with one of these elements twice, over 1 MiB, or that does not end properly. An error is never an empty list.

**ETag** is text without a meaning. It is sent back as it came, with its quotes.

**Errors** are told apart by the status, and by `Code` in the answer where it is there:

| Answer | Meaning |
|---|---|
| 404 with `NoSuchKey`, or without a code for an object | There is no such file |
| 404 with `NoSuchBucket` | The storage is gone |
| `RequestTimeTooSkewed`, or 400, 401 or 403 with a `Date` more than 14 minutes from the clock of this computer | That clock is wrong |
| `AuthorizationHeaderMalformed` | The region is wrong |
| `QuotaExceeded`, 507 | The storage is full |
| 401, other 403 | The login is refused |
| 409, 412, or 404 with `NoSuchKey` for a write | Another file is there, or another write was at the same time. Read again |
| 429, 5xx, `RequestTimeout` | Busy |

**Conditions** (`If-Match`, `If-None-Match: *`) are used only if a test showed that this service obeys them: the wrong ones were refused, with the object unchanged afterwards, and the right ones were written. A client is correct without them. **Deleting is never made to depend on one.** Before a client deletes the file of another device, the key that this device had must have been replaced. Then it reads the file once more, and deletes it only if it is the recorded one.

## 5. What a client keeps to

1. **Tags.** A tag or hash only saves a download. A client remembers it only for a file that a saved round has merged, with the storage and the vault. It reads its own file before every upload in any case (merging.md, section 9), and every other file at least once a day. For a file without a tag it remembers the SHA-256, to know it again before it deletes it.
2. **A complete round** has a complete list, and every file in it was read or is known by its tag. Without one, a client does not say that everything is synced, does not report missing files and deletes nothing.
3. **Partial rounds.** A client that does not read all files at once begins with its own, then takes those that waited longest.
4. **Joining** reads all files (merging.md, section 10). It can refuse more than 64 files or 64 MiB, before anything is created.
5. **One place.** Uploads go to one storage at a time. A change of the storage is made under the upload lock, and an upload that was prepared before it is not sent any more.
6. **Uploads can wait.** What only came from other devices is in storage already. If nothing else needs an upload, a client can wait up to an hour with it. Otherwise all devices would answer every change with an upload. It does not wait if the user asks for a sync, or if a file in storage is missing, damaged or older than before.
7. **Removing a device from our server** also ends the access of all that came in through it. The list does not name devices without access, so nobody can say through whom a device came whose `addedBy` is not there. The user sees those that the removed one added, chooses which of them go too, and is warned of a device whose `addedBy` the vault does not know either. The client ends the access of each chosen device. Then it looks again until nobody is left that one of the removed ones added meanwhile, and gives up after 20 times.
8. **A device that was removed** asks the storage nothing more, once it has saved that.
9. **Before a client deletes files,** it reads each one again and deletes only what it has merged. Its own file is checked as in step 1 of an upload, because a copy of the device can have saved another one. On our server, it ends the access of all others first, and then deletes the vault.

## 6. Google Drive

The files are in the user's own Drive, in a folder that they can see. Drive knows everything by an id, and names can repeat. So the names of section 1 are folders and files there:

```text
y3p                     a folder at the top of the Drive
  <vault id>            a folder. Its id is the folder id in a pairing code
    <device id>.y3p     the file of one device
```

A client asks only for the permission `drive.file`, with which it sees what y3p itself made. It checks that the account is the one with the account id of the settings, before it reads or writes anything. All requests go to `https://www.googleapis.com`.

| Operation | Request |
|---|---|
| Account | `GET /drive/v3/about` with `fields=user(permissionId,emailAddress)`: the account id and name |
| List | `GET /drive/v3/files` with `q='<folder id>' in parents and trashed = false`, all pages. Then the folder itself |
| Folder | `GET /drive/v3/files/<folder id>` with `fields=id,mimeType,trashed` |
| Find vaults | Folders with the id of a vault as their name |
| Read | `GET /drive/v3/files/<file id>` with `alt=media` |
| Write | `PATCH /upload/drive/v3/files/<file id>` with `uploadType=media`, or `POST /upload/drive/v3/files` with `uploadType=multipart` for a new file. The answer has to say `trashed` and `sha256Checksum` |
| Make a folder | `POST /drive/v3/files`, only for whoever connects the vault |
| Delete | `PATCH /drive/v3/files/<file id>` with `{"trashed": true}` |

**The folder is asked for with every list, after it.** Drive answers the list of a deleted folder like that of an empty one. If the folder is not there, is in the trash or is no folder, the storage is gone. A client never makes it again by itself, because the other devices look for the old one. The same goes for a single file that is not found.

**Every client takes the same folder.** Whoever connects a vault looks for a folder with its id anywhere, because a user can rename or move folders, and takes the oldest. If there is none, it makes one, looks again and takes the oldest then.

**A client moves files into the trash and never deletes them for good.** Drive knows no conditions, so another device can save in the same moment. Before that, the file must still have the tag that is expected.

**A write can end in the trash.** Drive accepts one for a file that is there. If the answer says `trashed`, or has another checksum than the file, nothing was stored, and the client looks again.

**Two files of one device** can be there if an answer got lost. Then the older one counts, by `createdTime` and then by id, for everybody. The others are moved into the trash by that device alone, after it has written the one that counts.

**Tags** are the SHA-256 of the file in hex: that of the downloaded bytes, and `sha256Checksum` in a list. Drive ignores conditions, so a client does not send any.

A list with `incompleteSearch`, more than 1,000 names or more than 100 pages is an error. So is a page or an id that was there already, or a file without an id or a name.

| Answer | Meaning |
|---|---|
| 401 | The login has ended. The client gets a new one, once |
| 403 with `storageQuotaExceeded` | The storage is full |
| 403 with `rateLimitExceeded`, `userRateLimitExceeded` or `dailyLimitExceeded`, 429, 5xx | Busy |
| Other 403 | The login is refused |
| 404 for a file | There is no such file, if the folder is still there |

## 7. OneDrive

The files are in the folder that OneDrive keeps for each app, usually `Apps/y3p`. OneDrive knows them by their path:

```text
<folder of the app>
  <vault id>            a folder
    <device id>.y3p     the file of one device
```

A client asks only for the permission `Files.ReadWrite.AppFolder`. The answers do not say whose files they are, so whoever signs in compares the account with the one in the settings, before anything is read or written. The login goes only to `https://graph.microsoft.com`. Below, `<app>` is `/v1.0/me/drive/special/approot` there.

| Operation | Request |
|---|---|
| List | `GET <app>:/<vault id>:/children`, all pages |
| Folder | `GET <app>:/<vault id>`. The answer has `folder` and its `id` |
| Make the folder | `GET <app>`, which makes that one if it is missing, then `POST /v1.0/me/drive/items/<its id>/children`: OneDrive answers 400 to `POST <app>/children`. Only for whoever connects the vault |
| Find vaults | `GET <app>/children`: folders with the id of a vault as their name |
| Read | `GET <app>:/<vault id>/<device id>.y3p`, and then the bytes: see below |
| Write a new file | `PUT /v1.0/me/drive/items/<id of the folder>:/<device id>.y3p:/content?@microsoft.graph.conflictBehavior=fail` |
| Write over a file | `PUT <app>:/<vault id>/<device id>.y3p:/content` with `If-Match` |
| Delete | `DELETE <app>:/<vault id>/<device id>.y3p`, with `If-Match` if there is a tag |

**A folder that is gone is never made again by itself.** If it is not there, or is no folder, the storage is gone. OneDrive makes the folders of a path that is written to. So a new file is written into the folder with its id, and a path is only written to with `If-Match`.

**Tags** are the `eTag` of a file. One that is not 1 to 200 visible ASCII characters is an error, because it goes into a header. OneDrive ignores `If-None-Match`.

**A write** is done once the client has read the file back and it is the same. The answer to the write must have its name and size too. OneDrive has no other checksum than its own `quickXorHash`, which is not made against somebody who lies.

**The bytes** are at another host. The answer about the file has the address, `@microsoft.graph.downloadUrl`. It works without a login for a short time, so it is a secret itself: it is used at once and never saved. A client asks it only with `https`, sends no login or cookie, and follows no redirect. The number of bytes must be the `size` of that answer. If the address is missing or does not give the file, the client asks `<app>:/<vault id>/<device id>.y3p:/content`, with the login. That is a redirect today, which is an error. Microsoft has announced that such addresses end from April 2027 on, and that this request gives the bytes itself then.

**A list** has further pages if there is `@odata.nextLink`. That address must be the same one as before up to the `?`, or it is an error. So are more than 1,000 names, more than 100 pages, a page or a name that was there already, and an item without a name.

| Answer | Meaning |
|---|---|
| 401 | The login has ended. The client gets a new one, once |
| 404 with `error` in JSON | There is no such file, if the folder is still there |
| 404 for a write, 409, 412 | Another file is there, or none any more. Read again |
| 507, `quotaLimitReached` | The storage is full |
| 423, 429, 5xx, `activityLimitReached` | Busy |
| Other 403 | The login is refused |
