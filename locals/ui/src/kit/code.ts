import { t } from '@local/locales'

// Kit codes as people type them: spec/codes.md, sections 2 and 3. Whether a code is right, only the core knows.

/** 5 symbols each, from left to right */
export function groupsOf(code: string): string[] {
  return code.split('-')
}

/** What was typed, as it stands on the kit but without the hyphens. */
export function symbolsOf(typed: string): string {
  return typed
    .replace(/[\t\n\r \-]/g, '')
    .replace(/[a-z]/g, letter => letter.toUpperCase())
    .replaceAll('O', '0')
    .replace(/[IL]/g, '1')
}

/** Whether it has as many symbols as a kit code, and only such symbols. */
export function isWhole(typed: string): boolean {
  return /^[0-9A-HJKMNP-TV-Z]{30}$/.test(symbolsOf(typed))
}

/** What is wrong with it at first sight, or nothing. */
export function codeError(typed: string): string | undefined {
  if (isWhole(typed))
    return undefined
  const { length } = symbolsOf(typed)
  return length === 30
    ? t('kit.notInCodes')
    : t('kit.codeLength', { number: length })
}
