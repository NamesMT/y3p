import { Buffer } from 'node:buffer'
import { deflateSync } from 'node:zlib'

// QR codes for the tests, made by the crate `qrcodegen`, and files with them. Everything in them is invented.

export interface Code {
  text: string
  /** How many squares a side has. */
  size: number
  /** One bit for each square, row by row, in base64. */
  squares: string
}

/** A setup link as long as usual. */
export const LINK: Code = {
  text: 'otpauth://totp/Northwind:alex%40mail.example?secret=GEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQ&issuer=Northwind&algorithm=SHA1&digits=6&period=30',
  size: 49,
  squares: '/gCI/Jy/wS0vRfPQbqDoNmxrt1IAKO2l261R/mBC7BY9UYdxB/qqqqqq/gGcfG4RAL54Y+Eevlhr2yNKvDvJtlyHhP8o1A/VXBKjRz5R2wdpECK8o6naR0IlXgfIEMnESNrrf5GWO/cGX+mhABCeuURtmpc+lIMjlosz61hsE50pSq208OukPukvhOvmsab8TNEQWv5upXqv/GJRG05Hh/RZ+fS+bpA7uzQGu7f+enb4vIIx5DBjgy4rrkO93mDf8Wsokk5UOyhbl7bTQN7umnfpFdKPyWkSs6v42heo1E03/OeBnL+U4p0c628Q/YbhyGlAKIDjFqvnTfqAS5sVxsY/hJWtV6rwXq3HljELryk+E++V1/Mr8GTG60Na5PhRBKVLx0Lh/usplhhngA==',
}

export const OTHER_LINK: Code = {
  text: 'otpauth://totp/Shop:minh?secret=GEZDGNBVGY3TQOJQ&issuer=Shop',
  size: 33,
  squares: '/oy/P8FeMJBumm4rt1prxdunoRrsEvTRB/qqqv4BMPMAt1J2pc5xXLsRorvpebX0PJctHfVRhw2vivjh85CocW9fs+MjKVzTgvyo23g02hMZMjms7YisCPb8BD05F37z5SB6vvZ7+4BV2Ea/ow7rUFnD8cumJ9+91jt+puufFIkEyuDh/pZ1OAA=',
}

/** Its codes count uses, so it cannot be added. */
export const COUNTER_LINK: Code = {
  text: 'otpauth://hotp/Bank:alex?secret=GEZDGNBVGY3TQOJQ&counter=1',
  size: 33,
  squares: '/pT/P8FSEJBukmQrt1Z4xdujIxrsEbHRB/qqqv4BsIMAtxJ2pcA9XLsr8LvpaojwPJ2llfVSZsaviBqe85CCoT9fv1szKSqgk/yS92I0z6OfIjx0bhithYr8BGuzF37qnQR7tqNj+oBz+Ma/upTrUFTH8cuhKd+91g9epupnFIkE5eTh/ul1OAA=',
}

/** The first of two parts of a Google Authenticator export, with two accounts. */
export const EXPORT: Code = {
  text: 'otpauth-migration://offline?data=Ci0KFGludmVudGVkLWtleS1vbmUtMDAxEgRhbGV4GglOb3J0aHdpbmQgASgBMAIKKAoUaW52ZW50ZWQta2V5LXR3by0wMDISBG1pbmgaBFNob3AgASgBMAIQARgCIAAo0gk%3D',
  size: 53,
  squares: '/kTAn1Qj/BDV3iuPkG6qYCIxZLt1feCOcNXbrJlf5UouwV5XRd2RB/qqqqqqr+AWfZFJ+AC+ein/uHvjZ9p6NOsNVpFdQX1C+GAK7Zcy4ZZlbJrlp5iMk9jVznAr6VzoHS46DS/xeA8Vacot+Bc6O4PBbrb644xhinLQH8Ok2zENnkLhjvrlOrLG3GAx6kuCeEd6KzMvhN1ZghdrGFdrn/R4/R1/x8ZBvHRvRqq6SWrK3qARkB8UGRGg/A2Po+f/SmOSBwqw7iimO+V4Yo097eSN/an6C0hhHCEC4cRMZK+u+NULBocIeBiKfogHXYavHkQRxosQWCE7pPrXHKwxRtyk2rAQKJYp+TcSdNcsLcMKNUk0J3w39zEinJ1YwI3koSxnkSSOj9bg+gB8osdKtEf5kCqtzipQXeHRSr0YutB6+XhfvdXOrjxrIu6k/7AS9H8EKukEgOqv6rRbc8Q6AA==',
}

/** Another export, in three parts with five accounts. The second also has a code that counts uses. */
export const PARTS: [Code, Code, Code] = [
  {
    text: 'otpauth-migration://offline?data=Ci0KFGludmVudGVkLWtleS1vbmUtMTAxEgRhbGV4GglOb3J0aHdpbmQgASgBMAIKKAoUaW52ZW50ZWQta2V5LXR3by0xMDISBG1pbmgaBFNob3AgASgBMAIQARgDIAAoriw%3D',
    size: 49,
    squares: '/mIwx5S/wVgSCOfQboFfU+xrt1sk9OGl26VP/mnC7BXuUYpRB/qqqqqq/gBNtEW9APvEb+F5VVgwCKFOMsKXlk9xGGIGUiHohSUw5X0zvzJrCT54Y0IYAMNP6weQKgAkFTGa7aulOIba5ijjZrgH8G6sz3x1OK4Q3o805xIaUbsqSOfGMuvrPwavnKvmUY20ZJER+pXmpxqplGEbE0xEV/HQ+g2/cjJit9jyIP3lDhWX5qMJLrhiCb4QTyVt7jE+CayQ6vL8v8VfC3goI/+GO2uoSnSYvWUzjmM8QaP+kkxT22bJp+6wq4Eahq8PT6bi5XjloJrjzffne/uAfAkXxsV/v9ap26pwTXLFktE7q+Q+Nq/l1kkmfO5i6niWHWlZBdrttWbh/o1hhQwZgA==',
  },
  {
    text: 'otpauth-migration://offline?data=CigKFGludmVudGVkLWtleS10aHJlZS0zEgRhbGV4GgRCYW5rIAEoATABCigKFGludmVudGVkLWtleS1mb3VyLTA0EgRhbGV4GgRQb3N0IAEoATACEAEYAyABKK4s',
    size: 49,
    squares: '/gO+Z2y/wXBnzvPQbqkpJPBrt0Gq6gIl26o+f3WC7BX8kZYxB/qqqqqq/gFUfHlcANN8s/tYuxJWAAAMCmX4ETGuwWSWhTmZchSl3Zy9h9+mDjoJpF1vp14+LBrgRiqiATKn63Uy/+q2RiRSTSyblO1Ivp/qO7JVGZNHvY5/lqdAS8RWCAhGfnPf2rfnsXXMU40QWuauv5+r3GFZFJxFw/XA+7/+pKncpzN8IKWU3Q/qPWg446QTTqxf98bi1thPDjjxZQ+EOtlozjZWGyCIA+2/zArp+mKzSVNNhqfkqqnd65uAYPXBZJ0dSbV+iILgFdHBsNDjIm/3uvsAewUSpcX/tXSu0mvwQH5EVdFrpPl/8b+F1qqiRA3y6WwmWnU5BYq846SQ/q7vP90TgA==',
  },
  {
    text: 'otpauth-migration://offline?data=CisKFGludmVudGVkLWtleS1maXZlLTA1EgRtaW5oGgdMaWJyYXJ5IAEoATACEAEYAyACKK4s',
    size: 37,
    squares: '/raCE/wWdPZQbrb1brt19VB126XrJ67BclkRB/qqqq/gBG/GAM44n4l9Yhgpzpan60S4uwXddU3r1+Aj/ENILNvbZ7driyh8lnw7TdLHKegnUccU9srU6BAjy0di/NnN8rQTWbh7SWSfxJQifbLWO3XWRz/CvavFjr9pXggbpdlOXqbU4fsAU1gUY/jtnqoQXkmxFLqUi4/l0Tc6sC6GWc3RBXfvZm/uxCk7gA==',
  },
]

/** The normal kit code of `spec/codes.md`. */
export const KIT: Code = {
  text: '2G008-20C20-A1G71-04GM2-RC1M7-0ZRRW',
  size: 25,
  squares: '/m2/wQoQbqzrt1IV263S7BVJB/qq/gETAL4nPhiQknSktzUz7hdijuxPEAK4YFF5oqCOmP2AZcZ/imuQXfF7qr+N1mgu6yybBB/Y/px4gA==',
}

/** The kit code of type 2 in `spec/codes.md`. */
export const OTHER_KIT: Code = {
  text: '340GA-28D24-AHJ79-14MMJ-TC9N7-4YQEP',
  size: 25,
  squares: '/k6/wW1Qbr7rt1fV26ay7BBRB/qq/gH9AIKY50ChXRrQ9yQj3pNs5RyMHFot4Xlpp4mCn/wAdkR/jqpQRXE7or+N0zXe6TWbBCE4/v4XgA==',
}

export const WEBSITE: Code = {
  text: 'https://shop.example/get-the-app',
  size: 29,
  squares: '/iej/BYC0G6WRLt1vLXbr0UuwTHhB/qqr+AbQwBer2bUK+2NjsrbibrR0Zg1w+UyP7Ff72ZtLIPD35NaAU0NNec+1GQb0fhuT/1c/4BXnHP5jeqQWFsbutgfndUcCW6AY2cFPQ1f5JjYAA==',
}

export interface Look {
  /** Pixels of the web page for each square. */
  scale?: number
  dark?: string
  light?: string
  /** How many squares wide the space around the code is. */
  margin?: number
}

/** Draws a code as web pages do. */
export function svg({ size, squares }: Code, { scale = 4, dark = '#000', light = '#fff', margin = 4 }: Look = {}): string {
  const bits = Uint8Array.fromBase64(squares)
  const all = size + 2 * margin
  let path = ''
  for (let at = 0; at < size * size; at++) {
    if (bits[at >> 3]! & 128 >> at % 8)
      path += `M${at % size},${Math.floor(at / size)}h1v1h-1z`
  }
  return `<svg width=${all * scale} height=${all * scale} viewBox="${-margin} ${-margin} ${all} ${all}" shape-rendering=crispEdges>
    <rect x=${-margin} y=${-margin} width=${all} height=${all} fill="${light}" /><path d="${path}" fill="${dark}" />
  </svg>`
}

/** One part of a PNG file. Chrome checks their sums, so this makes them. */
function chunk(type: string, data: Uint8Array): Uint8Array {
  const body = new Uint8Array([
    ...new TextEncoder().encode(type),
    ...data,
  ])
  let sum = 0xFFFFFFFF
  for (const byte of body) {
    sum ^= byte
    for (let bit = 0; bit < 8; bit++) {
      sum = sum >>> 1 ^ (sum & 1
        ? 0xEDB88320
        : 0)
    }
  }
  const chunk = new Uint8Array(body.length + 8)
  const view = new DataView(chunk.buffer)
  view.setUint32(0, data.length)
  chunk.set(body, 4)
  view.setUint32(body.length + 4, ~sum >>> 0)
  return chunk
}

/** A black and white picture. Its size hardly matters for that of the file. */
export function png(width: number, height: number, isDark: (x: number, y: number) => boolean = () => false): Uint8Array {
  const header = new Uint8Array(13)
  const view = new DataView(header.buffer)
  view.setUint32(0, width)
  view.setUint32(4, height)
  // One bit for each pixel
  header[8] = 1
  // A byte before each row says how it is packed.
  const row = Math.ceil(width / 8) + 1
  const pixels = new Uint8Array(row * height)
  for (let y = 0; y < height; y++) {
    pixels.fill(255, y * row + 1, (y + 1) * row)
    for (let x = 0; x < width; x++) {
      if (isDark(x, y))
        pixels[y * row + 1 + (x >> 3)]! ^= 128 >> x % 8
    }
  }
  return new Uint8Array([
    ...Uint8Array.fromHex('89504e470d0a1a0a'),
    ...chunk('IHDR', header),
    ...chunk('IDAT', deflateSync(pixels)),
    ...chunk('IEND', new Uint8Array()),
  ])
}

/** How many pixels a square of a code has in these files, and how many squares the space around it. */
const SCALE = 4
const MARGIN = 4

export const sideOf = ({ size }: Code) => (size + 2 * MARGIN) * SCALE

export function darkIn({ size, squares }: Code): (x: number, y: number) => boolean {
  const bits = Uint8Array.fromBase64(squares)
  return (...pixel) => {
    const [x, y] = pixel.map(at => Math.floor(at / SCALE) - MARGIN) as [number, number]
    const at = y * size + x
    return Math.min(x, y) >= 0 && Math.max(x, y) < size && (bits[at >> 3]! & 128 >> at % 8) > 0
  }
}

/** Two codes in one picture, corner to corner. */
export function both(a: Code, b: Code): Code {
  const start = a.size + 2 * MARGIN
  const size = start + b.size
  const squares = new Uint8Array(Math.ceil(size * size / 8))
  const draw = (code: Code, from: number) => {
    const bits = Uint8Array.fromBase64(code.squares)
    for (let at = 0; at < code.size * code.size; at++) {
      const to = (from + Math.floor(at / code.size)) * size + from + at % code.size
      if (bits[at >> 3]! & 128 >> at % 8)
        squares[to >> 3]! |= 128 >> to % 8
    }
  }
  draw(a, 0)
  draw(b, start)
  return {
    text: `${a.text} ${b.text}`,
    size,
    squares: squares.toBase64(),
  }
}

export function pngOf(code: Code): Uint8Array {
  return png(sideOf(code), sideOf(code), darkIn(code))
}

/** Chrome writes no GIF. This one packs nothing: the list of patterns is emptied before it grows. */
export function gifOf(code: Code): Uint8Array {
  const side = sideOf(code)
  const isDark = darkIn(code)
  // Three bits for each number: 0 is black, 1 is white, 4 empties the list and 5 ends it.
  const numbers: number[] = []
  for (let at = 0; at < side * side; at++) {
    if (at % 2 === 0)
      numbers.push(4)
    numbers.push(isDark(at % side, Math.floor(at / side))
      ? 0
      : 1)
  }
  numbers.push(5)
  const packed = new Uint8Array(Math.ceil(numbers.length * 3 / 8))
  numbers.forEach((number, index) => {
    const at = index * 3
    packed[at >> 3]! |= number << at % 8
    packed[(at >> 3) + 1]! |= number << at % 8 >> 8
  })
  const pieces: number[] = []
  for (let at = 0; at < packed.length; at += 255) {
    const piece = packed.subarray(at, at + 255)
    pieces.push(piece.length, ...piece)
  }
  const sides = [
    side & 255,
    side >> 8,
    side & 255,
    side >> 8,
  ]
  return new Uint8Array([
    ...new TextEncoder().encode('GIF89a'),
    ...sides,
    // Two colours
    0x80,
    0,
    0,
    ...[0, 0, 0, 255, 255, 255],
    ...[0x2C, 0, 0, 0, 0],
    ...sides,
    0,
    2,
    ...pieces,
    0,
    0x3B,
  ])
}

/**
 * A film for Chrome's simulated camera, as Y4M: 1280 x 720 and 15 pictures a second. It shows each code for
 * a second, or an empty table for `null`, and Chrome starts it again at the end.
 */
export function filmOf(codes: (Code | null)[]): Uint8Array {
  const width = 1280
  const height = 720
  const scale = 10
  const shots = codes.map((code) => {
    const shot = new Uint8Array(width * height * 1.5)
    // The table is grey. After the brightness come the colours, and 128 is none.
    shot.fill(150, 0, width * height).fill(128, width * height)
    if (code) {
      const side = sideOf(code) / SCALE * scale
      const isDark = darkIn(code)
      const [left, top] = [(width - side) / 2, (height - side) / 2]
      for (let y = 0; y < side; y++) {
        for (let x = 0; x < side; x++) {
          shot[(top + y) * width + left + x] = isDark(x * SCALE / scale, y * SCALE / scale)
            ? 40
            : 220
        }
      }
    }
    return shot
  })
  const text = new TextEncoder()
  return Buffer.concat([
    text.encode(`YUV4MPEG2 W${width} H${height} F15:1 Ip A1:1 C420jpeg\n`),
    ...shots.flatMap(shot => Array.from({ length: 15 }, () => [
      text.encode('FRAME\n'),
      shot,
    ]).flat()),
  ])
}
