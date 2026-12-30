import type { Box } from '../model'

type Point = Pick<Box, 'x' | 'y'>
type Size = Pick<Box, 'width' | 'height'>

/** In pixels of the picture. A smaller part can hold no code that can be read: the smallest code has 21 squares on a side. */
export const SMALLEST = 32

const within = (value: number, min: number, max: number) => Math.max(min, Math.min(value, max))
const least = (side: number) => Math.min(SMALLEST, side)

/** Something to begin with, for those who don't draw. */
export function firstBox(picture: Size): Box {
  const side = Math.round(Math.min(picture.width, picture.height) / 3)
  const width = Math.max(side, least(picture.width))
  const height = Math.max(side, least(picture.height))
  return {
    x: Math.round((picture.width - width) / 2),
    y: Math.round((picture.height - height) / 2),
    width,
    height,
  }
}

/** The start and the length of one side */
function between(a: number, b: number, end: number): [number, number] {
  const start = Math.floor(within(Math.min(a, b), 0, end))
  const length = Math.ceil(within(Math.max(a, b), 0, end)) - start
  if (length >= least(end))
    return [start, length]
  return [
    within(Math.floor(start + (length - least(end)) / 2), 0, end - least(end)),
    least(end),
  ]
}

/** The box from one point to another, which can lie beyond the picture. `null` after a click, or little more. */
export function boxBetween(a: Point, b: Point, picture: Size): Box | null {
  if (Math.max(Math.abs(a.x - b.x) / least(picture.width), Math.abs(a.y - b.y) / least(picture.height)) < 1)
    return null
  const [x, width] = between(a.x, b.x, picture.width)
  const [y, height] = between(a.y, b.y, picture.height)
  return { x, y, width, height }
}

export function moved(box: Box, right: number, down: number, picture: Size): Box {
  return {
    ...box,
    x: within(box.x + right, 0, picture.width - box.width),
    y: within(box.y + down, 0, picture.height - box.height),
  }
}

/** Its upper left corner stays. */
export function resized(box: Box, wider: number, higher: number, picture: Size): Box {
  return {
    ...box,
    width: within(box.width + wider, least(picture.width), picture.width - box.x),
    height: within(box.height + higher, least(picture.height), picture.height - box.y),
  }
}
