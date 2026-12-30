# Roadmap

What we want to do next. Nothing here has a date, and the order can change. Do you miss something? [Tell us](https://github.com/NamesMT/y3p/issues/new/choose), or [take an item](./CONTRIBUTING.md): open an issue first, so that nobody does the same work twice.

Security problems don't belong here. Please [report them privately](./SECURITY.md).

## To repair

- **The page jumps when it opens with several vaults.** The wanted vault is there first, and the others follow about 25 ms later, one by one: the list of vaults in the full page grows, and in the popup the line for changing the vault appears. All that is below moves down. Give them their place from the start, without making the first vault wait.
- **A device that the server refuses is offered “Join as a new device”.** If that can't work, it can use up the pairing code. Find out first why the server refused it, and offer only what helps.

## Next

- **Starting fresh keys, step by step.** After a theft, or when somebody else may know the password or kit, y3p should lead through all of it: a new vault with new keys, the entries, the end of the old access, and the other devices. The [specification](./spec/merging.md#starting-fresh-keys) already says how.
- **The core on npm:** [`@y3p/core`](./packages/core/README.md) and `@y3p/import`.
- **An audit by independent security experts,** and what they find. [You can help](./CONTRIBUTING.md#try-to-break-it).

## Later

- Desktop apps, on the same core
- Mobile apps, on the same core

## To look into

Ideas and suggestions from reviews that nobody has checked yet. Each one moves up, or goes with a reason.

- **The same bytes on every computer.** Two builds on one computer are the same, but the WebAssembly that GitHub builds differs from one built elsewhere. If it didn't, anybody could check that a release comes from this code.
