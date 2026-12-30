import list from './common-passwords.txt?raw'

let passwords: Set<string> | undefined

/** 10 or more characters each, in lower case. `common-passwords-LICENSE.txt` says where they come from. */
export function commonPasswords(): ReadonlySet<string> {
  return passwords ??= new Set(list.trimEnd().split('\n'))
}

/** The text is in lower case. */
export function isCommon(text: string): boolean {
  return commonPasswords().has(text)
}
