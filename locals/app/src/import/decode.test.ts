import { describe, expect, it } from 'vitest'
import { decode, pictureSize } from './decode'

const hex = (text: string) => Uint8Array.fromHex(text.replaceAll(' ', ''))

// The start of a picture of 300 x 200 pixels in each format, as far as its size.
const PNG = '89504e470d0a1a0a 0000000d 49484452 0000012c 000000c8'
const JPEG = 'ffd8 ffe0 0004 4a46 ffc0 0011 08 00c8 012c'
const GIF = '474946383961 2c01 c800 00 00 00'
const WEBP = '52494646 00000000 57454250'
const FRAME = '2c 0000 0000 2c01 c800 00'

describe('the size of a picture', () => {
  it.each([
    ['PNG', PNG],
    ['JPEG', JPEG],
    ['JPEG with other bytes between its parts', 'ffd8 ffe0 0004 4a46 0102 ffff ffc4 0003 00 ffc2 0011 08 00c8 012c'],
    ['GIF', `${GIF} ${FRAME}`],
    ['GIF with colours and a comment', `474946383761 2c01 c800 80 00 00 ${'00'.repeat(6)} 21fe 02 4142 01 43 00 ${FRAME}`],
    ['GIF with a first frame that is larger than it says', `474946383961 0100 0100 00 00 00 2c 0a00 0500 2201 c300 00`],
    ['WebP', `${WEBP} 56503820 00000000 000000 9d012a 2c01 c800`],
    // 299 and 199, 14 bits each
    ['WebP without loss', `${WEBP} 5650384c 00000000 2f 2bc1 3100`],
    ['WebP with more parts', `${WEBP} 56503858 0a000000 10 000000 2b0100 c70000`],
  ])('%s', (_format, start) => {
    expect(pictureSize(hex(start))).toEqual({ width: 300, height: 200 })
  })

  it.each([
    ['nothing', ''],
    ['a text', '7b7d'],
    ['BMP', `424d ${'00'.repeat(60)}`],
    ['SVG', '3c737667 20'],
    ['a sound in the format of WebP', '52494646 00000000 57415645 666d7420'],
    ['PNG that starts with another part', '89504e470d0a1a0a 0000000d 74455874 0000012c 000000c8'],
    ['JPEG without a size', 'ffd8 ffe0 0004 4a46 ffda 0008'],
    ['JPEG with a part without a length', 'ffd8 ffe0 0000 ffc0 0011 08 00c8 012c'],
    ['WebP with an unknown part', `${WEBP} 41424344 00000000 000000 9d012a 2c01 c800`],
    ['GIF without a frame', `${GIF} 3b`],
  ])('not of %s', (_format, start) => {
    expect(pictureSize(hex(start))).toBeNull()
  })

  it('not if it is cut off anywhere', () => {
    const starts = [
      PNG,
      JPEG,
      `${GIF} ${FRAME.slice(0, -3)}`,
      `${WEBP} 56503820 00000000 000000 9d012a 2c01 c800`,
    ]
    for (const start of starts) {
      const bytes = hex(start)
      expect(pictureSize(bytes)).not.toBeNull()
      for (let length = 0; length < bytes.length; length++)
        expect(pictureSize(bytes.subarray(0, length))).toBeNull()
    }
  })
})

describe('a picture that says it is', () => {
  // Node.js has nothing that decodes pictures, so `Damaged` means that it was tried.
  it.each([
    [7680, 4320, 'Damaged'],
    [4320, 7680, 'Damaged'],
    [7681, 1, 'TooLarge'],
    [1, 7681, 'TooLarge'],
    [7680, 4321, 'TooLarge'],
    [2 ** 31, 2 ** 31, 'TooLarge'],
  ])('%d x %d pixels', async (width, height, code) => {
    const start = hex(PNG)
    const view = new DataView(start.buffer)
    view.setUint32(16, width)
    view.setUint32(20, height)
    await expect(decode(start)).rejects.toMatchObject({ code })
  })
})
