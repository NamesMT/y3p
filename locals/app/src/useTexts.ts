import type { Language } from '@local/locales'
import type { Ref } from 'vue'
import { isLanguage, languageFor, useLanguage } from '@local/locales'
import { shallowRef } from 'vue'
import { localValue, platform } from './platform'

const kept = localValue<Language | null>('language', null)

const choice = shallowRef<Language | null>(null)

/** Loads the texts, in the language that the user chose or that Chrome has. Before anything is drawn. */
export async function followLanguage(): Promise<void> {
  const use = async (chosen: unknown) => {
    choice.value = isLanguage(chosen)
      ? chosen
      : null
    const language = choice.value ?? languageFor(navigator.languages)
    await useLanguage(language)
    document.documentElement.lang = language
  }
  kept.watch(chosen => void use(chosen))
  await use(await kept.getValue().catch(() => null))
}

/** `null` is that of Chrome. `change` is for all pages. */
export function useLanguageChoice(): { language: Readonly<Ref<Language | null>>, change: (language: Language | null) => Promise<void> } {
  return {
    language: choice,
    change: language => language
      ? kept.setValue(language)
      : platform.local.remove('language'),
  }
}
