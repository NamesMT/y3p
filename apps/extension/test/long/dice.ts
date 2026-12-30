/** Gives the same numbers for the same seed. */
export class Dice {
  #state: number
  constructor(seed: number) {
    this.#state = seed >>> 0
  }

  /** From 0 up to, but without, 1. The usual "mulberry32". */
  roll(): number {
    this.#state = (this.#state + 0x6D2B79F5) >>> 0
    let mixed = this.#state
    mixed = Math.imul(mixed ^ (mixed >>> 15), mixed | 1)
    mixed ^= mixed + Math.imul(mixed ^ (mixed >>> 7), mixed | 61)
    return ((mixed ^ (mixed >>> 14)) >>> 0) / 2 ** 32
  }

  below(limit: number): number {
    return Math.floor(this.roll() * limit)
  }

  chance(part: number): boolean {
    return this.roll() < part
  }

  pick<T>(from: readonly T[]): T {
    if (!from.length)
      throw new Error('Nothing to pick from')
    return from[this.below(from.length)]!
  }
}
