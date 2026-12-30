import { ImportError } from '@y3p/import'

// A screen of 8K, also upright, as in `y3p-import`.
const MAX_SIDE = 7680
const MAX_PIXELS = 7680 * 4320

export interface Size {
  width: number
  height: number
}

/** A part of a picture, in its pixels. */
export interface Box extends Size {
  x: number
  y: number
}

const isTooLarge = ({ width, height }: Size): boolean => Math.max(width, height) > MAX_SIDE || width * height > MAX_PIXELS

/** Gives the pixels of a picture, or only of what is in the box. */
export async function decode(bytes: Uint8Array<ArrayBuffer>, box?: Box): Promise<ImageData> {
  const size = pictureSize(bytes)
  if (!size)
    throw new ImportError('NotRecognised')
  // Before Chrome unpacks it: a small file can become many gigabytes.
  if (isTooLarge(size))
    throw new ImportError('TooLarge')

  let picture: ImageBitmap
  try {
    picture = await createImageBitmap(new Blob([bytes]))
  }
  catch {
    throw new ImportError('Damaged')
  }
  try {
    if (isTooLarge(picture))
      throw new ImportError('TooLarge')
    // A photo can stand upright although its file says otherwise, so the sides are those of the result.
    const { x, y, width, height } = within(picture, box)
    const context = new OffscreenCanvas(width, height).getContext('2d', { willReadFrequently: true })!
    context.drawImage(picture, -x, -y)
    return context.getImageData(0, 0, width, height)
  }
  finally {
    picture.close()
  }
}

/** The box in whole pixels, without what lies outside of the picture. */
function within({ width, height }: Size, box: Box = { x: 0, y: 0, width, height }): Box {
  const cut = (at: number, end: number) => Math.min(Math.max(at, 0), end)
  const x = cut(Math.floor(box.x), width - 1)
  const y = cut(Math.floor(box.y), height - 1)
  return {
    x,
    y,
    width: Math.max(cut(Math.ceil(box.x + box.width), width) - x, 1),
    height: Math.max(cut(Math.ceil(box.y + box.height), height) - y, 1),
  }
}

/**
 * How large a picture says that it is, without decoding it. `null` if it is not PNG, JPEG, GIF or WebP, by
 * its first bytes, or is cut off before that. Chrome goes by the same bytes, and not by the name or type.
 */
export function pictureSize(bytes: Uint8Array): Size | null {
  const view = new DataView(bytes.buffer, bytes.byteOffset, bytes.byteLength)
  const text = (at: number, length: number) => String.fromCharCode(...bytes.subarray(at, at + length))
  try {
    if (text(0, 8) === '\x89PNG\r\n\x1A\n' && text(12, 4) === 'IHDR') {
      return {
        width: view.getUint32(16),
        height: view.getUint32(20),
      }
    }
    if (text(0, 3) === '\xFF\xD8\xFF')
      return jpegSize(view)
    if (['GIF87a', 'GIF89a'].includes(text(0, 6)))
      return gifSize(view)
    if (text(0, 4) === 'RIFF' && text(8, 4) === 'WEBP')
      return webpSize(view, text(12, 4))
  }
  catch (error) {
    // It read after the end.
    if (!(error instanceof RangeError))
      throw error
  }
  return null
}

function jpegSize(view: DataView): Size | null {
  let at = 2
  while (true) {
    // As Chrome's decoder does it, everything between two parts is skipped.
    while (view.getUint8(at) !== 0xFF)
      at++
    while (view.getUint8(at) === 0xFF)
      at++
    const marker = view.getUint8(at++)
    // No marker, or one without a length
    if (marker <= 0x01 || (marker >= 0xD0 && marker <= 0xD7))
      continue
    // The end, or the start of the pixels
    if (marker === 0xD9 || marker === 0xDA)
      return null
    // The start of a frame. Three of these numbers mean something else.
    if (marker >= 0xC0 && marker <= 0xCF && ![0xC4, 0xC8, 0xCC].includes(marker)) {
      return {
        width: view.getUint16(at + 5),
        height: view.getUint16(at + 3),
      }
    }
    const length = view.getUint16(at)
    if (length < 2)
      return null
    at += length
  }
}

/** Of the first frame too: Chrome enlarges the picture if that one does not fit. */
function gifSize(view: DataView): Size | null {
  const colours = view.getUint8(10)
  let at = 13
  if (colours & 0x80)
    at += 3 * 2 ** ((colours & 7) + 1)
  while (view.getUint8(at) === 0x21) {
    at += 2
    // Pieces, each with its length first. The last one is empty.
    while (view.getUint8(at) !== 0)
      at += view.getUint8(at) + 1
    at++
  }
  if (view.getUint8(at) !== 0x2C)
    return null
  const [screenWidth, screenHeight, x, y, width, height] = [6, 8, at + 1, at + 3, at + 5, at + 7]
    .map(at => view.getUint16(at, true)) as [number, number, number, number, number, number]
  return {
    width: Math.max(screenWidth, x + width),
    height: Math.max(screenHeight, y + height),
  }
}

function webpSize(view: DataView, part: string): Size | null {
  if (part === 'VP8 ')
    return { width: view.getUint16(26, true) & 0x3FFF, height: view.getUint16(28, true) & 0x3FFF }
  if (part === 'VP8L') {
    const sides = view.getUint32(21, true)
    return { width: (sides & 0x3FFF) + 1, height: (sides >> 14 & 0x3FFF) + 1 }
  }
  if (part === 'VP8X') {
    const side = (at: number) => view.getUint16(at, true) + view.getUint8(at + 2) * 2 ** 16 + 1
    return {
      width: side(24),
      height: side(27),
    }
  }
  return null
}
