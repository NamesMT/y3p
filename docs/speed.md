# Is y3p fast and small enough?

The programs that measured are in the history of the repository, up to commit `23f162b0`.

Measured on 2026-12-26 with the core of commit `9f31ee9`.

| Question | Target | Measured | |
|---|---|---|---|
| How long does unlocking take on a modest laptop? | 1 second | 0.24 s with 1,000 entries on [an office laptop](#on-an-office-laptop), 0.71 s on a processor that Chrome slows down 4 times | Met |
| How large is the WebAssembly file? | 500 KB compressed | 397 KB with gzip | Met |

Unlocking with the password is slow on purpose: about nine tenths of that time is Argon2id, which makes guessing passwords slow too. Everything else takes at most 0.12 s with 1,000 entries, also 4 times slower.

**The computer:** AMD Ryzen AI 9 HX 370 (24 threads), Linux in WSL2 on Windows. No other work ran, only the usual background services (load about 1), except where it says so. Each time is the median of 5 runs.

## In the browser

How long does each step take in Chrome, and how much memory does the core need?

| | As it is | 4 times slower | Memory of the core |
|---|---|---|---|
| Load the core | 23 ms | 48 ms | 1.1 MiB |
| Unlock an empty vault with the password, 64 MiB setting | 161 ms | 647 ms | 65.3 MiB |
| The same, 32 MiB setting | 131 ms | 574 ms | 33.3 MiB |
| **Unlock 1,000 entries with the password, 64 MiB setting** | **179 ms** | **711 ms** | 65.5 MiB |
| Open 1,000 entries with the session key, without the password | 33 ms | 94 ms | 4.3 MiB |
| List 1,000 entries | 19 ms | 40 ms | 4.3 MiB |
| Merge the file of another device, 1,000 entries, 100 of them changed | 36 ms | 121 ms | 11.3 MiB |
| Seal 1,000 entries (encrypt them into a new file) | 15 ms | 48 ms | 6.4 MiB |
| Copy a saved file of 4 MiB into the core and hash it | 9 ms | 34 ms | 13.1 MiB |
| The same with 16 MiB, the largest file | 34 ms | 136 ms | 49.5 MiB |

An unlocked browser keeps the session key, so most openings are the fast kind. The 64 MiB setting is the default, and 32 MiB is for devices that are short of memory.

**How it was measured:** `pnpm run build && pnpm -F @y3p/core measure`, in Chromium 161 without a window. Every run gets a new page and loads the core again. A second time, all medians were within about 10%. The vault has 1,000 passwords without old ones, and its file is 230 KB.

**What it does not say:**

- A larger vault takes longer. Unlocking one with about 12,000 entries takes about 1.3 s on the processor that is slowed down 4 times.
- Time and memory of an extension around the core are not in it: no user interface, no saving, no network.
- Chrome makes the processor look slower by pausing the page. Memory stays as fast as on this computer, and Argon2id depends on memory a lot. So a real laptop can give other numbers. [One was measured](#on-an-office-laptop).
- The memory is how far the memory of the core reaches at the end. WebAssembly memory can grow but not shrink: it is given back when the page or worker closes. The browser itself needs more.

## On an office laptop

How long do they take on a Lenovo ThinkPad V15 G2 (AMD Ryzen 7 5700U, 16 threads) with Windows, Chrome 158 and several antivirus programs? Measured on 2026-12-29 with the page of `measure:page`, and the core of that day.

| | Time |
|---|---|
| Load the core | 13 ms |
| Unlock an empty vault with the password, 64 MiB setting | 223 ms |
| The same, 32 MiB setting | 194 ms |
| **Unlock 1,000 entries with the password, 64 MiB setting** | **241 ms** |
| Open 1,000 entries with the session key, without the password | 39 ms |
| List 1,000 entries | 17 ms |
| Merge the file of another device, 1,000 entries, 100 of them changed | 55 ms |
| Seal 1,000 entries | 23 ms |
| Copy a saved file of 16 MiB into the core and hash it | 63 ms |

## On a phone

How long do the same steps take on a fast phone, a OnePlus 13?

| | Time |
|---|---|
| Load the core | 10 ms |
| Unlock an empty vault with the password, 64 MiB setting | 207 ms |
| The same, 32 MiB setting | 198 ms |
| **Unlock 1,000 entries with the password, 64 MiB setting** | **230 ms** |
| Open 1,000 entries with the session key, without the password | 38 ms |
| List 1,000 entries | 18 ms |
| Merge the file of another device, 1,000 entries, 100 of them changed | 49 ms |
| Seal 1,000 entries | 20 ms |
| Copy a saved file of 4 MiB into the core and hash it | 19 ms |
| The same with 16 MiB | 75 ms |

The core needs as much memory as on the computer.

**How it was measured:** on 2026-12-29, with the page of `measure:page` and the core of that day, in Chrome 159, plugged in. A first run on 2026-12-26, on battery and with other work, was about as fast: 235 ms for the 1,000 entries. Each time is the median of 5 runs.

**What it does not say:** This is one of the faster phones, so it says little about cheap or old ones.

## As a normal program

How fast is the same core without a browser?

| | Time | Largest memory of the program |
|---|---|---|
| Unlock an empty vault with the password, 64 MiB setting | 99 ms | 66.6 MiB |
| The same, 32 MiB setting | 80 ms | 34.5 MiB |
| Unlock 1,000 entries with the password, 64 MiB setting | 104 ms | 66.8 MiB |
| Open 1,000 entries with the session key | 6.5 ms | 7.6 MiB |
| List 1,000 entries | 0.4 ms | 7.6 MiB |
| Merge the file of another device, 1,000 entries, 100 of them changed | 17 ms | 18.1 MiB |
| Seal 1,000 entries | 7.1 ms | 10.2 MiB |

So WebAssembly takes about 1.6 times as long for Argon2id, and 2 to 5 times as long for opening, merging and sealing.

**How it was measured:** `cargo run --release -p y3p-core --example measure`, with the same vaults as in the browser. Every run is a new process. A second time, all medians were within about 10%.

**What it does not say:** The memory is that of the whole process, of which 2.6 MiB are the program and the file. So it cannot be compared exactly with the column for the browser. Only Linux on this processor was measured, no phone.

## Size

How much does an extension have to ship?

| | Plain | gzip | brotli |
|---|---|---|---|
| WebAssembly | 1,230 KB | **397 KB** | 289 KB |
| JavaScript around it | 93 KB | 16 KB | |

**How it was measured:** the build prints it, and fails if the WebAssembly is over 500 KB with gzip. 1 KB is 1,000 bytes here.

**What it does not say:** The user interface of the extension is not in it.

## How many entries fit

How many entries can a vault have before it is too large to sync? The limit for uploads is 4 MiB.

| | |
|---|---|
| 1,000 typical entries | 349,481 bytes (0.33 MiB) |
| Each one more | about 333 bytes |
| Typical entries in 4 MiB | **about 12,500** |

**How it was measured:** Typical means 600 codes and 400 passwords of 20 characters with 2 old ones each, changed on 3 devices. All have a name, an account and a website, and every tenth has a short note. `cargo nextest run -p y3p-core size_of_1000 --no-capture` prints the first number. The second comes from the same vault with 1,000 to 12,000 entries, measured once. The code for this is not in the repository. The third is calculated from that, with encryption and padding.

**What it does not say:** Long notes need much more: one note can have 64 KiB, and 63 such notes fill the 4 MiB. A larger vault, up to 16 MiB, still works on its own device, but is no longer uploaded.

## Memory in bad cases

How much memory can files need that somebody made for that purpose? Such files have the largest possible number of tiny parts.

| Case | WebAssembly | Normal program | Who can cause it |
|---|---|---|---|
| Opening a file of 5.7 MB with 571,414 tiny records | 386 MiB | 612 MiB | Somebody who has the vault key and can replace the saved file on the device. From storage, a file of this size is not opened. |
| The same file, restored as a backup | 605 MiB | 998 MiB | Somebody who has the key of that vault and gets the user to restore the file. |
| Syncing with a file of 4.2 MB with 415,000 such records, then sealing | 465 MiB | 767 MiB | Somebody who has the vault key and can write to the storage, for example with a hacked device of the user. |
| Syncing with 16 devices, each with 17,000 small entries that no other device has | 787 MiB, then `TooLarge` | 1,109 MiB | Somebody who has the vault key and can write to the storage, or 16 honest devices with nothing in common, which does not happen in normal use. |
| The same with 4 devices | 197 MiB | not measured | Somebody who has the vault key and can write to the storage, or 4 honest devices with nothing in common. |
| Syncing with 16 devices, each with 62 different notes of 64 KiB | 190 MiB, then `TooLarge` | 193 MiB | Somebody who has the vault key and can write to the storage, or 16 honest devices with very many long notes. |

Somebody **without** the vault key can cause none of this: the core reads the contents of a file only after its encryption has been checked. With the key they could read the whole vault, which is worse than a full memory. If the core gets no more memory in the browser, it stops with an error, wipes its memory, and the saved vault stays as it was.

**How it was measured:** once each, in a release build with one process per case. WebAssembly: how far the memory reaches at the end. Normal program: the largest memory of the process. Both include about 33 MiB of an Argon2id run before. The code for this is not in the repository.

**What it does not say:** These are the worst cases that we found, not a proven maximum. When Chrome stops a page or an extension because of memory was not tested.

## How hard is guessing the password?

Is a vault with the 32 MiB setting easier to attack than one with 64 MiB? The settings are Argon2id with 64 MiB and 3 passes, or 32 MiB and 6 passes, both with 1 lane.

**First: a stolen file alone cannot be attacked by guessing passwords.** Its password slot also needs the secret key, 128 bits calculated from the vault key that are never in the synced storage in a readable form; each device keeps it on its disk. The numbers below are only for somebody who has the file and the secret key, for example from the disk of a device, from a pairing code that they opened, or from a strict recovery kit.

### Measured

Guesses per second at the 64 MiB setting, by others, with programs for finding passwords:

| Hardware | Guesses per second | Source |
|---|---|---|
| NVIDIA RTX 5090 | 2,207 | [Benchmark log, hashcat 8.0.0](https://www.onlinehashcrack.com/tools-benchmark-hashcat-nvidia-rtx-5090.php) |
| NVIDIA RTX 4090 | 1,703 | [Release notes of hashcat 7.0.0](https://github.com/hashcat/hashcat/blob/master/docs/releases_notes_v7.0.0.md) |
| AMD RX 7900 XTX | 1,367 | The same release notes |
| NVIDIA RTX 5080 | 1,164 | [Blog post about a thesis, hashcat 7.1.2](https://dev.to/treszyk/architecture-vs-brute-force-what-i-learned-benchmarking-kdfs-for-my-thesis-18bo) |
| NVIDIA GTX 1660 Ti | 360 | The same blog post |
| Processor: Intel i7-14700K, AMD Ryzen 9 9900X | 96 to 110, 92 to 109 | The same release notes |

Both settings, by us, only on the processor of the computer above, with [argon2-cffi](https://pypi.org/project/argon2-cffi/):

| Processes at once | 64 MiB | 32 MiB | 32 MiB is easier by |
|---|---|---|---|
| 1 | 7.2 per second | 9.2 per second | 1.28 times |
| 12 | 50.2 per second | 56.8 per second | 1.13 times |
| 24 | 65.8 per second | 71.5 per second | 1.09 times, very uneven |

This was measured earlier than the rest, with other work running on the computer. The code for this is not in the repository.

### Calculated, not measured

We found no published speed of any graphics card for 32 MiB with 6 passes and 1 lane. So these are estimates from other settings on the same cards:

| Hardware | Guesses at 32 MiB compared with 64 MiB |
|---|---|
| RTX 4090, L40S | about 0.94 times: slightly harder |
| RTX 5090 | about 1.12 to 1.25 times |
| RTX 5080, GTX 1660 Ti | about 1.2 to 1.3 times, the weakest estimate |
| RX 7900 XTX | not estimated |
| Chips built for this purpose | up to nearly 2 times, only an argument |

- A guess moves about 512 MiB through memory at the 64 MiB setting, and 544 MiB at 32 MiB. A card that is limited by the speed of its memory is therefore slightly slower at 32 MiB. [Measurements on an L40S](https://gist.github.com/mimi89999/c4230180104de3de4c441953fee22ea3) with 4 to 256 MiB fit this within about 8%.
- A card that is limited by the size of its memory gains, because twice as many guesses fit at once. The [RTX 5090 at other settings](https://www.onlinehashcrack.com/tools-benchmark-hashcat-nvidia-rtx-5090.php) and [John the Ripper on the same card](https://github.com/openwall/john/issues/5809) show some of that.
- A chip built for this pays for memory. At 32 MiB it needs half as much for about the same time.

### Conclusion

**Keep both settings, and 64 MiB stays the default.** On graphics cards the two are about equal, and even 1.3 times as many guesses is worth less than half a bit of the password. One more random character does far more. 64 MiB is the default because of chips built for this purpose, and because [RFC 9106](https://www.rfc-editor.org/rfc/rfc9106.html) prefers more memory over more passes. Both settings are well above the minimum that [OWASP](https://cheatsheetseries.owasp.org/cheatsheets/Password_Storage_Cheat_Sheet.html) recommends.

**What it does not say:** No graphics card was tested by us. Nothing is measured for chips built for this purpose, and what a guess costs in money was not looked at. Several cards together are faster by their number, and new ones will be faster too.
