import { useData } from 'vitepress'

// What the pages under “Tests” share. They work without a server: nothing that somebody fills in or creates there leaves
// the browser.

export type Bytes = Uint8Array<ArrayBuffer>

/** A text of the sheet `site.csv`: `config.ts` puts those of the tests into these pages. */
export function useTexts(): (key: string) => string {
  const { frontmatter } = useData()
  return key => frontmatter.value.texts[`site.${key}`]
}

/** What a test needs after the page was loaded again. Without storage, it lasts as long as the page. */
export function recall<T>(name: string): T | null {
  try {
    return JSON.parse(localStorage.getItem(name) ?? 'null')
  }
  catch {
    return null
  }
}
export function remember(name: string, value: unknown): void {
  try {
    if (value === null)
      localStorage.removeItem(name)
    else
      localStorage.setItem(name, JSON.stringify(value))
  }
  catch {}
}

/** While a page is open: another tab changed what stands under this name. Gives what stops it. */
export function onRemembered(name: string, look: () => void): () => void {
  const hear = ({ key }: StorageEvent) => {
    // `null`: all of it was deleted.
    if (key === name || key === null)
      look()
  }
  addEventListener('storage', hear)
  return () => removeEventListener('storage', hear)
}

const LETTERS = 'ABCDEFGHIJKLMNOPQRSTUVWXYZ234567'

export function toBase32(bytes: Bytes): string {
  const bits = Array.from(bytes, byte => byte.toString(2).padStart(8, '0')).join('')
  return bits.match(/.{5}/g)!.map(five => LETTERS[Number.parseInt(five, 2)]).join('')
}
export function fromBase32(text: string): Bytes {
  const bits = Array.from(text, letter => LETTERS.indexOf(letter).toString(2).padStart(5, '0')).join('')
  return Uint8Array.from(bits.match(/.{8}/g)!, eight => Number.parseInt(eight, 2))
}

/** The code of now, and the ones before and after it, as websites accept them: RFC 6238 with SHA-1 and 30 seconds */
export async function codesAround(secret: Bytes, now = Date.now()): Promise<string[]> {
  const key = await crypto.subtle.importKey('raw', secret, { name: 'HMAC', hash: 'SHA-1' }, false, ['sign'])
  return await Promise.all([-1, 0, 1].map(async (by) => {
    const counter = new DataView(new ArrayBuffer(8))
    counter.setBigUint64(0, BigInt(Math.floor(now / 30_000) + by))
    const mac = new DataView(await crypto.subtle.sign('HMAC', key, counter))
    const at = mac.getUint8(19) & 15
    return String((mac.getUint32(at) & 0x7FFFFFFF) % 1_000_000).padStart(6, '0')
  }))
}

export const toBase64 = (bytes: ArrayBuffer): string => btoa(String.fromCharCode(...new Uint8Array(bytes)))
export const fromBase64 = (text: string): Bytes => Uint8Array.from(atob(text), letter => letter.charCodeAt(0))
