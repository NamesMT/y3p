/** In the format, an icon has at most this many bytes. */
const LIMIT = 64

const characters = new Intl.Segmenter('en', { granularity: 'grapheme' })

/** The first one or two characters of a text, as a reader counts them. `null` for the letter of the name. */
export function iconText(text: string): string | null {
  let icon = ''
  for (const { segment } of Array.from(characters.segment(text.trim())).slice(0, 2)) {
    if (new TextEncoder().encode(icon + segment).length > LIMIT)
      break
    icon += segment
  }
  return icon || null
}
