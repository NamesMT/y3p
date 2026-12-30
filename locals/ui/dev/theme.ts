import type { Component } from 'vue'
import type { Look } from '../src/index'
import { isLanguage, useLanguage } from '@local/locales'
import { computed, createApp, reactive, watchEffect } from 'vue'
import { applyTheme, builtInThemes, originalHues, readTheme, tintedTheme } from '../src/index'
import '../src/css/main.css'
import 'virtual:uno.css'

// The theme of the page is in its address: `?look=large&mode=dark`, or a theme file as `?theme={"format":1,…}`.
// The page `looks.html` can change it.

const address = new URLSearchParams(location.search)
const read = readTheme(address.get('theme') ?? '')
const file = 'theme' in read
  ? read.theme
  : null

export const chosen = reactive({
  look: file?.look ?? (address.get('look') ?? 'calm') as Look,
  mode: (address.get('mode') ?? 'system') as 'light' | 'dark' | 'system',
  /** `null` for the colours of the look itself */
  hues: null as typeof originalHues[Look] | null,
})

/** A look with the chosen colours. */
export function themeOf(look: Look) {
  if (chosen.hues)
    return tintedTheme(look, chosen.hues, chosen.hues.strength)
  return file?.look === look
    ? file
    : builtInThemes[look]
}

/** Where the colour controls stand. */
export const hues = computed(() => chosen.hues ?? originalHues[chosen.look])

/** Draws a page for developing, in the chosen theme, and with `?language=vi` in another language. */
export async function start(page: Component): Promise<void> {
  const language = address.get('language')
  await useLanguage(isLanguage(language)
    ? language
    : 'en')
  document.documentElement.lang = language ?? 'en'
  watchEffect(() => applyTheme(document.documentElement, themeOf(chosen.look), chosen.mode))
  createApp(page).mount('#app')
}
