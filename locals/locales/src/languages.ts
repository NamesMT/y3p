/** All languages of y3p. English is the one that the others are translated from. */
export const languages = {
  'en': 'English',
  'de': 'Deutsch',
  'es': 'Español',
  'fr': 'Français',
  'ja': '日本語',
  'ko': '한국어',
  'pt-BR': 'Português (Brasil)',
  'ru': 'Русский',
  'vi': 'Tiếng Việt',
  'zh-CN': '简体中文',
}
export type Language = keyof typeof languages

export const isLanguage = (code: unknown): code is Language => typeof code === 'string' && Object.hasOwn(languages, code)

/** The first of these that y3p has, as `navigator.languages` gives them. */
export function languageFor(wanted: readonly string[]): Language {
  for (const tag of wanted) {
    let locale
    try {
      locale = new Intl.Locale(tag).maximize()
    }
    catch {
      continue
    }
    const { language, script } = locale
    if (language === 'pt')
      return 'pt-BR'
    // Whoever reads traditional characters gets the next language of the list.
    if (language === 'zh' && script === 'Hans')
      return 'zh-CN'
    if (isLanguage(language))
      return language
  }
  return 'en'
}
