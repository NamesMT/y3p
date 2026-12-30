import { describe, expect, it } from 'vitest'
import { boxBetween, firstBox, moved, resized, SMALLEST } from './box'

const picture = { width: 1000, height: 600 }

describe('a drawn box', () => {
  it('has whole pixels, and all that the mouse went over', () => {
    expect(boxBetween({ x: 100.7, y: 50.2 }, { x: 300.1, y: 250.9 }, picture)).toEqual({
      x: 100,
      y: 50,
      width: 201,
      height: 201,
    })
  })

  it('is the same drawn backwards', () => {
    const [a, b, c, d] = [
      { x: 100, y: 50 },
      { x: 300, y: 250 },
      { x: 300, y: 50 },
      { x: 100, y: 250 },
    ]
    const box = {
      x: 100,
      y: 50,
      width: 200,
      height: 200,
    }
    expect([
      boxBetween(a, b, picture),
      boxBetween(b, a, picture),
      boxBetween(c, d, picture),
      boxBetween(d, c, picture),
    ]).toEqual([box, box, box, box])
  })

  it('ends at the edge of the picture', () => {
    expect(boxBetween({ x: 900, y: 500 }, { x: 5000, y: 5000 }, picture)).toEqual({
      x: 900,
      y: 500,
      width: 100,
      height: 100,
    })
    expect(boxBetween({ x: 100, y: 100 }, { x: -80, y: -3 }, picture)).toEqual({ x: 0, y: 0, width: 100, height: 100 })
  })

  it('is none after a click, and never too thin for a code', () => {
    expect(boxBetween({ x: 100, y: 100 }, { x: 100, y: 100 }, picture)).toBeNull()
    expect(boxBetween({ x: 100, y: 100 }, { x: 99 + SMALLEST, y: 100 }, picture)).toBeNull()
    expect(boxBetween({ x: 100, y: 100 }, { x: 300, y: 102 }, picture)).toEqual({
      x: 100,
      y: 101 - SMALLEST / 2,
      width: 200,
      height: SMALLEST,
    })
    // Beside the edge, where it cannot grow to both sides
    expect(boxBetween({ x: 100, y: 0 }, { x: 300, y: 2 }, picture)).toEqual({
      x: 100,
      y: 0,
      width: 200,
      height: SMALLEST,
    })
    expect(boxBetween({ x: 100, y: 598 }, { x: 300, y: 900 }, picture)).toEqual({
      x: 100,
      y: 600 - SMALLEST,
      width: 200,
      height: SMALLEST,
    })
  })

  it('is the whole of a tiny picture', () => {
    const tiny = { width: 20, height: 9 }
    expect(firstBox(tiny)).toEqual({ x: 0, y: 0, ...tiny })
    expect(boxBetween({ x: 0, y: 0 }, { x: 20, y: 5 }, tiny)).toEqual({ x: 0, y: 0, ...tiny })
  })
})

describe('by keyboard', () => {
  const box = {
    x: 400,
    y: 200,
    width: 200,
    height: 200,
  }

  it('starts in the middle', () => {
    expect(firstBox(picture)).toEqual(box)
  })

  it('moves, and stops at every edge with its size', () => {
    expect(moved(box, -10, 10, picture)).toEqual({ ...box, x: 390, y: 210 })
    expect(moved(box, -9999, -9999, picture)).toEqual({ ...box, x: 0, y: 0 })
    expect(moved(box, 9999, 9999, picture)).toEqual({ ...box, x: 800, y: 400 })
  })

  it('changes its size, and stops at the edge and at the smallest', () => {
    expect(resized(box, 10, -10, picture)).toEqual({ ...box, width: 210, height: 190 })
    expect(resized(box, 9999, 9999, picture)).toEqual({ ...box, width: 600, height: 400 })
    expect(resized(box, -9999, -9999, picture)).toEqual({ ...box, width: SMALLEST, height: SMALLEST })
  })
})
