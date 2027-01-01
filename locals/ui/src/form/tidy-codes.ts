/** The codes of a text, one per line, without empty lines and the spaces around them */
export const linesOf = (text: string): string[] => text.split(/[\r\n]+/).map(line => line.trim()).filter(Boolean)

/**
 * A copied list of recovery codes with one code per line: without bullets, and numbers such as `1.` or `2)`, and with
 * columns below each other. `null` if it has nothing of that. One space alone is part of a code, as in `1234 5678`.
 */
export function tidyCodes(text: string): string | null {
  const lines = linesOf(text)
  const codes = lines
    .flatMap(line => line.split(/\t+|\s{2,}|\s+(?=\d{1,3}[.)]\s|[•▪◦●☐□])/))
    .map(code => code.replace(/^(?:\d{1,3}[.)]\s+|[-*]\s+|[•▪◦●☐□]\s*)/, '').trim())
    // The number can have a column of its own.
    .filter(code => code && !/^(?:\d{1,3}[.)]|[-*•▪◦●☐□])$/.test(code))
  return codes.length && codes.join('\n') !== lines.join('\n')
    ? codes.join('\n')
    : null
}

/** What the vault takes, in bytes */
export function fits(text: string): boolean {
  const lines = linesOf(text)
  return lines.length <= 100 && lines.every(line => new TextEncoder().encode(line).length <= 256)
}
