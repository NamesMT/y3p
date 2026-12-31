import type { FoundCode, ImportRow } from '../src/index'

// Invented data for `import.html`.

function row(index: number, name: string, change: Partial<ImportRow> = {}): ImportRow {
  return {
    index,
    name,
    account: 'alex@example.com',
    already: 'no',
    withEntry: null,
    chosen: true,
    reason: null,
    websites: [],
    differs: [],
    leftOut: [],
    ...change,
  }
}
const refused = { already: 'invalid', chosen: false } as const

/** One of every kind */
export const rows: ImportRow[] = [
  row(0, 'GitHub', {
    websites: ['https://github.com', 'https://gist.github.com'],
  }),
  row(1, 'Cloudflare', {
    leftOut: ['cloudflare login'],
  }),
  row(2, 'Google', {
    already: 'same',
    withEntry: 'Google',
    chosen: false,
    differs: ['notes'],
  }),
  row(3, 'Forum', {
    already: 'same',
    withEntry: 'Old forum',
    inTrash: true,
    chosen: false,
  }),
  row(4, 'Bank', { already: 'sameName', withEntry: 'Bank' }),
  row(5, 'GitHub', { already: 'repeated', withEntry: 'GitHub', chosen: false }),
  row(6, 'Metro Pass', {
    ...refused,
    account: null,
    reason: 'counter',
  }),
  row(7, '', {
    ...refused,
    account: null,
    reason: 'secretInText',
  }),
]

/** From a list of passwords, which has a code too */
export const passwords: ImportRow[] = [
  row(0, 'forum.example', {
    kind: 'password',
    websites: ['https://forum.example'],
  }),
  row(1, 'Shop', {
    kind: 'password',
    already: 'sameName',
    withEntry: 'Shop',
    leftOut: ['http://shop.example'],
  }),
  row(2, 'Shop'),
  row(3, 'Metro Pass', {
    ...refused,
    account: null,
    reason: 'noPassword',
  }),
  row(4, 'Old forum', {
    kind: 'password',
    trashed: true,
    chosen: false,
  }),
]

/** From Bitwarden */
export const bitwarden: ImportRow[] = [
  row(0, 'Forum', {
    kind: 'password',
    passkey: 'withPassword',
    websites: ['https://forum.example'],
    leftOut: ['androidapp://example.forum'],
    lacks: ['websiteRules', 'passkeys', 'fields'],
  }),
  row(1, 'Forum', {
    websites: ['https://forum.example'],
  }),
  ...([
    'passkey',
    'note',
    'card',
    'identity',
    'sshKey',
    'document',
  ] as const).map((reason, at) => row(at + 2, `Item ${at + 1}`, {
    ...refused,
    account: null,
    reason,
  })),
  row(8, 'Old bank', {
    kind: 'password',
    passkey: 'only',
    archived: true,
    chosen: false,
  }),
  // A passkey in the file could not be read.
  row(9, 'Shop', {
    kind: 'password',
    already: 'same',
    withEntry: 'Shop',
    chosen: false,
    leftOut: ['http://shop.example'],
    lostVersions: 2,
    lacks: ['passkeys'],
  }),
]

/** From a file of y3p */
export const tokens: ImportRow[] = [
  row(0, 'Registry', { kind: 'token', lostVersions: 2 }),
  row(1, 'Forge', {
    kind: 'token',
    already: 'same',
    withEntry: 'Forge',
    differs: ['expiry', 'earlier'],
    chosen: false,
  }),
]

/** As in the drawing */
export const few: ImportRow[] = [
  row(0, 'GitHub'),
  row(1, 'Cloudflare'),
  row(2, 'Google', { already: 'same', withEntry: 'Google', chosen: false }),
  row(3, 'Metro Pass', {
    ...refused,
    account: null,
    reason: 'counter',
  }),
  row(4, '', {
    ...refused,
    account: null,
    reason: 'secret',
  }),
]

/** Some of them did not open. */
export function withPasswords(opened: number): ImportRow[] {
  return [
    row(0, 'GitHub'),
    ...[1, 2, 3].map(index => index <= opened
      ? row(index, `Work ${index}`)
      : row(index, '', {
          ...refused,
          account: null,
          reason: 'password',
        })),
  ]
}

export const many: ImportRow[] = Array.from({ length: 1000 }, (_, index) => row(index, `Website ${index + 1}`))

const long = 'averyveryverylongaccountnamewithoutanyspaces.'.repeat(4)
export const hostile: ImportRow[] = [
  row(0, '<img src=x onerror=alert(1)>', { account: `${long}@example.com` }),
  row(1, 'مصرف', { account: '\u202Emoc.elpmaxe@hnil' }),
  row(2, long, { account: 'Ngân hàng Việt' }),
  row(3, long, {
    ...refused,
    reason: 'tooLong',
  }),
]

export const codes: FoundCode[] = [
  {
    name: 'GitHub',
    account: 'alex@example.com',
    part: null,
    problem: null,
  },
  {
    name: 'Example mail',
    account: null,
    part: null,
    problem: null,
  },
  {
    name: '',
    account: null,
    part: { number: 1, count: 3 },
    problem: null,
  },
  {
    name: '',
    account: null,
    part: null,
    problem: 'notSetup',
  },
]

/** Squares that look like a QR code and are none */
function drawCode(context: OffscreenCanvasRenderingContext2D, x: number, y: number, side: number): void {
  const square = side / 25
  const fill = (colour: string, column: number, row: number, count: number) => {
    context.fillStyle = colour
    context.fillRect(x + column * square, y + row * square, count * square, count * square)
  }
  context.fillStyle = '#fff'
  context.fillRect(x - 2 * square, y - 2 * square, side + 4 * square, side + 4 * square)
  let random = 7
  for (let place = 0; place < 625; place++) {
    random = random * 48271 % 2147483647
    if (random % 2)
      fill('#222', place % 25, Math.floor(place / 25), 1)
  }
  for (const [column, row] of [
    [0, 0],
    [18, 0],
    [0, 18],
  ] as const) {
    fill('#fff', column === 0
      ? 0
      : 17, row === 0
      ? 0
      : 17, 8)
    fill('#222', column, row, 7)
    fill('#fff', column + 1, row + 1, 5)
    fill('#222', column + 2, row + 2, 3)
  }
}

/** Where the red square is in `website()`: the tests look for it on the screen. */
export const target = {
  x: 160,
  y: 260,
  width: 220,
  height: 220,
}

/** A picture of a website. With `marked`, a plain red square is in place of the code. */
export function website(marked: boolean, width = 1280, height = 720): ImageBitmap {
  const canvas = new OffscreenCanvas(width, height)
  const context = canvas.getContext('2d')!
  context.fillStyle = '#f4f5f7'
  context.fillRect(0, 0, width, height)
  context.fillStyle = '#333'
  context.font = '600 40px sans-serif'
  context.fillText('Set up two-factor login', 48, 90)
  context.font = '26px sans-serif'
  context.fillText('Scan this code with your app.', 48, 140)
  if (marked) {
    context.fillStyle = '#f00'
    context.fillRect(target.x, target.y, target.width, target.height)
  }
  else {
    drawCode(context, target.x, target.y, target.width)
  }
  return canvas.transferToImageBitmap()
}

/** What stands for the picture of the camera: a phone with a code, drawn again and again. */
export function camera(): MediaStream {
  const code = new OffscreenCanvas(640, 360)
  const context = code.getContext('2d')!
  context.fillStyle = '#17233a'
  context.fillRect(0, 0, 640, 360)
  context.translate(320, 180)
  context.rotate(-0.08)
  drawCode(context, -85, -85, 170)
  const canvas = document.createElement('canvas')
  canvas.width = 640
  canvas.height = 360
  const drawing = canvas.getContext('2d')!
  setInterval(() => drawing.drawImage(code, 0, 0), 100)
  return canvas.captureStream(10)
}
