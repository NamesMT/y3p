/** A random whole number from 0 to `limit` - 1, each equally likely. For `generate`. */
export function randomBelow(limit: number): number {
  const drawn = new Uint32Array(1)
  // The numbers from here on would make the first ones likelier.
  const end = 2 ** 32 - 2 ** 32 % limit
  do
    crypto.getRandomValues(drawn)
  while (drawn[0]! >= end)
  return drawn[0]! % limit
}
