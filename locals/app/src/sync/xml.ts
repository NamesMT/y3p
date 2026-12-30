import { StorageError } from './storage'

// Reads the answers of S3. They come from outside, and a worker has no `DOMParser`. Everything that these
// answers do not need is refused: document types, other entities, comments, CDATA.

export interface Element {
  name: string
  children: Element[]
  /** Only of an element without children. */
  text: string
}

const MOST_DEEP = 8
const TAG = /<(?:\?xml [^<>?]*\?|\/([\w.-]+)\s*|([\w.-]+)((?:\s+[\w:.-]+\s*=\s*(?:"[^"<]*"|'[^'<]*'))*)\s*(\/?))>/y
const REFERENCES: Record<string, string> = {
  amp: '&',
  lt: '<',
  gt: '>',
  quot: '"',
  apos: '\'',
}

function fail(): never {
  throw new StorageError('notStorage')
}

function character(code: number): string {
  const isAllowed = code === 9 || code === 10 || code === 13
    || (code >= 0x20 && code < 0xD800) || (code > 0xDFFF && code < 0xFFFE) || (code > 0xFFFF && code <= 0x10FFFF)
  return isAllowed
    ? String.fromCodePoint(code)
    : fail()
}

function plain(text: string): string {
  return text.replace(/&([^;&]*)(;?)/g, (_, name: string, end: string) => {
    if (!end)
      return fail()
    const [, hex, decimal] = /^#(?:x([\da-f]{1,6})|(\d{1,7}))$/i.exec(name) ?? []
    if (hex || decimal) {
      return character(hex
        ? Number.parseInt(hex, 16)
        : Number(decimal))
    }
    return Object.hasOwn(REFERENCES, name)
      ? REFERENCES[name]!
      : fail()
  })
}

/** The outermost element. Whatever is not whole or not understood gives `notStorage`. */
export function readXml(text: string): Element {
  const top: Element = { name: '', children: [], text: '' }
  const open = [top]
  let at = text.startsWith('\uFEFF')
    ? 1
    : 0
  while (at < text.length) {
    const next = text.indexOf('<', at)
    const words = text.slice(at, next < 0
      ? undefined
      : next)
    const inside = open.at(-1)!
    if (inside === top) {
      if (words.trim())
        fail()
    }
    else {
      inside.text += plain(words)
    }
    if (next < 0)
      break
    TAG.lastIndex = next
    const tag = TAG.exec(text) ?? fail()
    at = TAG.lastIndex
    const [all, closes, opens, , isEmpty] = tag
    if (closes) {
      if (open.length === 1 || open.pop()!.name !== closes)
        fail()
    }
    else if (opens) {
      if (open.length > MOST_DEEP || (inside === top && top.children.length))
        fail()
      const element: Element = { name: opens, children: [], text: '' }
      inside.children.push(element)
      if (!isEmpty)
        open.push(element)
    }
    else if (top.children.length || text.slice(0, next).trim().replace('\uFEFF', '') || !all) {
      // The declaration comes first.
      fail()
    }
  }
  return open.length === 1 && top.children.length === 1
    ? top.children[0]!
    : fail()
}

export const all = ({ children }: Element, name: string): Element[] => children.filter(child => child.name === name)

/** The text of the only child with this name. `null` if there is none. */
export function textIn(element: Element, name: string): string | null {
  const [found, again] = all(element, name)
  if (again || found?.children.length)
    fail()
  return found?.text ?? null
}
