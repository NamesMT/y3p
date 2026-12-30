// What the user did, for the test to read.
globalThis.seen = []
for (const type of ['click', 'keydown'])
  addEventListener(type, event => globalThis.seen.push(event.key ?? event.target.localName))
