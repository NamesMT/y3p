import type { Grid } from '@y3p/core'
import type { Bytes } from './types'
import { readFileSync } from 'node:fs'

// Helpers for the tests. All accounts and secrets are invented.

/** The files of the tests in Rust, whose README says what they are. */
export function file(name: string): Bytes {
  return new Uint8Array(readFileSync(new URL(`../../../crates/y3p-import/tests/files/${name}`, import.meta.url)))
}

export const LINK = 'otpauth://totp/Northwind:alex?secret=GEZDGNBV'

/** A QR code with `LINK` in it. */
const ROWS = `
#######..###....#.#...#######
#.....#....##.#..#..#.#.....#
#.###.#..###..###.#...#.###.#
#.###.#.#.##.....#.##.#.###.#
#.###.#.#.#.#...#.###.#.###.#
#.....#..##..##.#...#.#.....#
#######.#.#.#.#.#.#.#.#######
.........#..#.#.#.###........
##...###.##.#.##.##.#...##...
.#.###....#...##.#.#.#.##.#..
#####.##.#.##.##.##....#.#...
##..##.##.##..##..#....#.#...
##...######..#.#....#.##...##
..####....#.#####.########.##
...#..#..##..#.##.#..#..##...
...###.#....#.###.....#####.#
#.##..#...#.#.##.#..##.#.##..
#.#.##.####....######.####.##
#####.###.#.##.#.#.##....##.#
#.#..#.#.#.#....#.##.###.#.##
#.#.###.##.##.##.#..#####.#.#
........#...#.##..###...#....
#######.###.#####..##.#.#....
#.....#.####..##...##...#..#.
#.###.#..###.#.#...######....
#.###.#...#..#.###.###....#.#
#.###.#..#..#####.####..#.##.
#.....#.#.###.##..#..#.#..#.#
#######.##..#.#.####.###..#..`.trim().split('\n')

const CODE: Grid = {
  size: ROWS.length,
  dark: Uint8Array.from(ROWS.join(''), square => Number(square === '#')),
}

export interface Picture {
  rgba: Uint8ClampedArray<ArrayBuffer>
  width: number
  height: number
}

/** Draws a code in these colours, 4 pixels for a square, and the usual space around it. */
export function draw(dark = '000000ff', light = 'ffffffff', code = CODE): Picture {
  const size = (code.size + 8) * 4
  const rgba = new Uint8ClampedArray(size * size * 4)
  const [darkPixel, lightPixel] = [
    Uint8Array.fromHex(dark),
    Uint8Array.fromHex(light),
  ]
  for (let y = 0; y < size; y++) {
    for (let x = 0; x < size; x++) {
      const [column, row] = [
        (x >> 2) - 4,
        (y >> 2) - 4,
      ]
      const isDark = column >= 0 && column < code.size && code.dark[row * code.size + column] === 1
      rgba.set(isDark ? darkPixel : lightPixel, (y * size + x) * 4)
    }
  }
  return { rgba, width: size, height: size }
}
