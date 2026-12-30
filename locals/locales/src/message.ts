// The small part of ICU messages that the sheets use: `README.md` explains it to whoever writes them.

export type Part
  = | string
  /** `#` inside of a plural has the name of that. */
    | { type: 'value', name: string }
    | { type: 'plural' | 'select', name: string, forms: Record<string, Part[]> }
    | { type: 'tag', name: string, parts: Part[] }

const NAME = /[a-z][a-z0-9]*/iy

/** Throws for whatever is not right in itself: the tests read every text. */
export function parse(text: string): Part[] {
  let at = 0

  function fail(): never {
    throw new SyntaxError(`Wrong at ${at}: ${text}`)
  }
  function take(what: string): void {
    if (!text.startsWith(what, at))
      fail()
    at += what.length
  }
  function space(): void {
    while (text[at] === ' ' || text[at] === '\n')
      at++
  }
  function name(): string {
    NAME.lastIndex = at
    const found = NAME.exec(text)?.[0] ?? fail()
    at += found.length
    return found
  }

  function argument(): Part {
    take('{')
    const argument = name()
    if (text[at] === '}') {
      at++
      return { type: 'value', name: argument }
    }
    take(', ')
    const type = name()
    if (type !== 'plural' && type !== 'select')
      return fail()
    take(',')
    const forms: Record<string, Part[]> = {}
    for (space(); text[at] !== '}'; space()) {
      const start = at
      while (at < text.length && !' {}'.includes(text[at]!))
        at++
      const form = text.slice(start, at)
      if (!form || form in forms)
        fail()
      space()
      take('{')
      forms[form] = parts('}', type === 'plural'
        ? argument
        : null)
      take('}')
    }
    at++
    if (!forms.other)
      fail()
    return { type, name: argument, forms }
  }

  function parts(end: string, counted: string | null): Part[] {
    const found: Part[] = []
    let plain = ''
    const add = (part: Part) => {
      if (plain)
        found.push(plain)
      plain = ''
      found.push(part)
    }
    while (at < text.length) {
      if (end && text.startsWith(end, at))
        break
      const char = text[at]!
      if (char === '{') {
        add(argument())
      }
      else if (char === '#' && counted !== null) {
        at++
        add({ type: 'value', name: counted })
      }
      else if (char === '<') {
        at++
        const tag = name()
        take('>')
        const inside = parts(`</${tag}>`, counted)
        take(`</${tag}>`)
        add({ type: 'tag', name: tag, parts: inside })
      }
      else if (char === '}' || char === '>') {
        fail()
      }
      else {
        plain += char
        at++
      }
    }
    if (plain)
      found.push(plain)
    return found
  }

  const found = parts('', null)
  if (at < text.length)
    fail()
  return found
}
