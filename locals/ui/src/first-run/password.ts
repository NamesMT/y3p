const WORD = /^[\p{L}\p{M}]{3,}$/u

/**
 * The core takes 4 characters or more, and the app warns of `weak` ones. `common` gets the text in lower case.
 * Characters are counted as in spec/codes.md, section 1.
 */
export function passwordStrength(password: string, common: (text: string) => boolean): 'refused' | 'weak' | 'fine' {
  const text = password.normalize('NFKC')
  const length = [...text].length
  if (length < 4)
    return 'refused'
  const words = text.split(/[ \-.,_]/).filter(part => WORD.test(part))
  return words.length < 4 && (length < 10 || common(text.toLowerCase()))
    ? 'weak'
    : 'fine'
}
