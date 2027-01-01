import type { Component } from 'vue'
import type { Platform } from './platform'
import { createApp } from 'vue'
import { followWaits } from './followWaits'
import { usePlatform } from './platform'
import { followLook } from './useLook'
import { followLanguage } from './useTexts'
import { openVaults } from './vault/client'
import '@local/ui/main.css'
import 'virtual:uno.css'

/** Draws a page. Beside `props` it gets the vaults, which are on their way while the look is read. */
export async function start(platform: Platform, page: Component, props: Record<string, unknown> = {}): Promise<void> {
  usePlatform(platform)
  const app = createApp(page, {
    ...props,
    vaults: openVaults(),
  })
  await Promise.all([
    followLook(),
    followLanguage(),
    followWaits(),
  ])
  app.mount('#app')
}
