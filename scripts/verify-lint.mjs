import assert from 'node:assert/strict'
import path from 'node:path'
import { ESLint } from 'eslint'

// Our own rules in `eslint.config.js`: for each one, a file that breaks it, and files that only look like it.
const eslint = new ESLint({
  cwd: path.resolve(import.meta.dirname, '..'),
})
const rules = [
  'max-lines',
  'no-restricted-globals',
  'no-restricted-syntax',
  'ts/no-restricted-imports',
  'vue/no-restricted-syntax',
  'vue/no-static-inline-styles',
  'vue/no-v-html',
]

/** What our rules say about a file that is not on the disk. */
async function lint(file, code) {
  const [result] = await eslint.lintText(code, { filePath: file })
  assert(result, `${file} is ignored`)
  for (const { fatal, message } of result.messages)
    assert(!fatal, `${file}: ${message}\n${code}`)
  return result.messages.filter(({ ruleId }) => rules.includes(ruleId))
}
async function refuses(file, code, rule, message = /./) {
  const found = await lint(file, code)
  assert.deepEqual(found.map(({ ruleId }) => ruleId), [rule], `${file}: ${code}`)
  assert.match(found[0].message, message)
}
async function allows(file, code) {
  assert.deepEqual(await lint(file, code), [], `${file}: ${code}`)
}
const template = html => `<template>\n  ${html}\n</template>\n`

const app = 'apps/extension/src/background/some.ts'
const appView = 'apps/extension/src/popup/Some.vue'
const web = 'apps/web/src/some.ts'
const webView = 'apps/web/src/Some.vue'
const shared = 'locals/app/src/vault/some.ts'
const sharedView = 'locals/app/src/page/Some.vue'
const ui = 'locals/ui/src/entry/some.ts'
const uiView = 'locals/ui/src/entry/Some.vue'
const part = 'locals/ui/src/parts/button/some.ts'

// `locals/ui` knows nothing of Chrome, storage, WXT or the core.
for (const code of [
  'chrome.runtime.getURL(\'/\')',
  'globalThis.chrome.runtime.getURL(\'/\')',
  'localStorage.setItem(\'look\', \'calm\')',
  'window.sessionStorage.clear()',
  'indexedDB.open(\'y3p\')',
  'navigator.storage.getDirectory()',
  'window.navigator.storage.getDirectory()',
]) {
  await refuses(ui, code, 'no-restricted-syntax', /props in, events out/)
  await refuses(part, code, 'no-restricted-syntax', /props in, events out/)
  await allows(app, code)
}
for (const from of [
  '@y3p/core',
  '@y3p/import',
  'wxt/browser',
  'wxt',
  '@wxt-dev/storage',
  '@local/app/platform',
  '@local/extension',
  '../../../../apps/extension/src/open',
  '../../../app/src/platform',
]) {
  await refuses(ui, `import { it } from '${from}'\nit()`, 'ts/no-restricted-imports', /props in, events out/)
  await refuses(part, `import '${from}'`, 'ts/no-restricted-imports', /props in, events out/)
  await refuses(ui, `export * from '${from}'`, 'ts/no-restricted-imports', /props in, events out/)
  await refuses(ui, `export const it = import('${from}')`, 'no-restricted-syntax', /props in, events out/)
  await allows(ui, `import type { It } from '${from}'\nexport type Its = It[]`)
}
await refuses(uiView, `<script setup lang="ts">\nimport { loadCore } from '@y3p/core'\n\nloadCore()\n</script>\n`, 'ts/no-restricted-imports')
await allows(app, `import { loadCore } from '@y3p/core'\nloadCore()`)

// `locals/app` knows no app, and nothing that only an extension has.
for (const file of [shared, 'locals/app/src/sync/http.ts']) {
  for (const code of [
    'chrome.runtime.getURL(\'/\')',
    'globalThis.chrome.runtime.getURL(\'/\')',
    'browser.storage.local.clear()',
    'export type Tab = chrome.tabs.Tab',
  ])
    await refuses(file, code, 'no-restricted-syntax', /platform\.ts/)
}
await refuses(sharedView, template('<p @click="chrome.runtime.reload()" />'), 'vue/no-restricted-syntax', /platform\.ts/)
for (const from of [
  'wxt/utils/storage',
  '@wxt-dev/storage',
  '#imports',
  '@local/extension',
  '../../../../apps/extension/src/open',
]) {
  await refuses(shared, `import { it } from '${from}'\nit()`, 'ts/no-restricted-imports', /platform\.ts/)
  await refuses(shared, `import type { It } from '${from}'\nexport type Its = It[]`, 'ts/no-restricted-imports', /platform\.ts/)
  await refuses(shared, `export const it = import('${from}')`, 'no-restricted-syntax', /platform\.ts/)
}
await allows(shared, `import { loadCore } from '@y3p/core'\nimport { platform } from '../platform'\nloadCore(platform)\nindexedDB.open('y3p')`)

// Only our own parts use Reka UI.
for (const file of [
  ui,
  app,
  web,
  shared,
  'locals/ui/dev/some.ts',
]) {
  await refuses(file, `import { DialogRoot } from 'reka-ui'\nDialogRoot()`, 'ts/no-restricted-imports', /src\/parts/)
  await refuses(file, `export const it = import('reka-ui')`, 'no-restricted-syntax', /src\/parts/)
}
await refuses(ui, `import type { DialogRootProps } from 'reka-ui'\nexport type Props = DialogRootProps`, 'ts/no-restricted-imports', /src\/parts/)
await allows(part, `import { DialogRoot } from 'reka-ui'\nDialogRoot()`)
await allows(part, `export const it = import('reka-ui')`)

const lines = 'start()\n'.repeat(11)
await refuses('apps/extension/src/entrypoints/popup/main.ts', lines, 'max-lines')
await refuses('apps/extension/src/entrypoints/background.ts', lines, 'max-lines')
await refuses('apps/extension/src/entrypoints/popup/App.vue', `<script setup lang="ts">\n${lines}</script>\n`, 'max-lines')
await allows(app, lines)

for (const [code, view] of [
  [ui, uiView],
  [app, appView],
  [web, webView],
  [shared, sharedView],
]) {
  await refuses(view, template('<p v-html="text" />'), 'vue/no-v-html')
  for (const name of [':innerHTML', '.innerHTML', ':inner-html'])
    await refuses(view, template(`<p ${name}="text" />`), 'vue/no-restricted-syntax', /HTML/)
  await refuses(code, 'place.innerHTML = text', 'no-restricted-syntax', /HTML/)
  await refuses(code, 'place!.outerHTML = text', 'no-restricted-syntax', /HTML/)
  await refuses(code, 'h(\'p\', { innerHTML: text })', 'no-restricted-syntax', /HTML/)

  await refuses(code, 'new RTCPeerConnection()', 'no-restricted-syntax', /WebRTC/)
  await refuses(code, 'new window.RTCPeerConnection()', 'no-restricted-syntax', /WebRTC/)

  await refuses(view, template('<p style="color: red" />'), 'vue/no-static-inline-styles')
  await allows(view, template('<p :style="{ width }" />'))

  await refuses(view, template('<p class="flex i-lucide-x" />'), 'vue/no-restricted-syntax', /data:/)
  await refuses(view, template('<p :class="open ? \'hover:i-lucide-x\' : \'\'" />'), 'vue/no-restricted-syntax', /data:/)
  await refuses(code, 'cn(\'flex i-lucide-x\')', 'no-restricted-syntax', /data:/)
  await allows(view, template('<p class="hi-there mi-2" />'))

  await refuses(code, 'window.open(address)', 'no-restricted-syntax', /src\/open\.ts/)
  await refuses(code, 'globalThis.open(address)', 'no-restricted-syntax', /src\/open\.ts/)
  await refuses(code, 'open(address)', 'no-restricted-globals', /src\/open\.ts/)
  await allows(code, 'const open = () => {}\nopen()\ndialog.open()')
  await refuses(view, template('<a href="https://example.com">Example</a>'), 'vue/no-restricted-syntax', /src\/open\.ts/)
  await refuses(view, template('<a :href="address">Example</a>'), 'vue/no-restricted-syntax', /src\/open\.ts/)
  await allows(view, template('<use href="#mark" />'))

  for (const sending of [
    'fetch(address)',
    'globalThis.fetch(address)',
    'navigator.sendBeacon(address)',
    'new WebSocket(address)',
    'new XMLHttpRequest()',
  ])
    await refuses(code, sending, 'no-restricted-syntax', /sync\/http\.ts/)

  // Still as the shared configuration has them
  await refuses(code, 'const enum Some { One }', 'no-restricted-syntax')
  await refuses(code, 'self.close()', 'no-restricted-globals')
}
await refuses(app, 'chrome.tabs.create({ url })', 'no-restricted-syntax', /src\/open\.ts/)
await refuses(app, 'chrome.windows.create({ url })', 'no-restricted-syntax', /src\/open\.ts/)
await refuses(app, 'const { tabs } = chrome\ntabs.create({ url })', 'no-restricted-syntax', /src\/open\.ts/)
for (const file of ['apps/web/src/open.ts', 'apps/web/src/sign-in.ts']) {
  await allows(file, 'window.open(\'/licenses.txt\')')
  await refuses(file, 'fetch(address)', 'no-restricted-syntax', /sync\/http\.ts/)
}
for (const file of ['apps/web/src/sw.js', 'apps/web/src/workers.ts']) {
  await allows(file, 'fetch(path)')
  await refuses(file, 'window.open(address)', 'no-restricted-syntax', /src\/open\.ts/)
  await refuses(file, 'place.innerHTML = text', 'no-restricted-syntax', /HTML/)
}
await allows('apps/extension/src/background/passkeys.ts', 'chrome.windows.create({ url })')

// What runs in web pages has nothing but itself.
const inPages = 'apps/extension/src/site-passkeys/page.ts'
await refuses(inPages, 'chrome.runtime.sendMessage(1)', 'no-restricted-syntax', /runs in web pages/)
await refuses(inPages, 'export const it = import(\'./asked\')', 'no-restricted-syntax', /runs in web pages/)
await refuses(inPages, 'import { it } from \'./asked\'\nit()', 'ts/no-restricted-imports', /runs in web pages/)
await refuses(inPages, 'fetch(address)', 'no-restricted-syntax', /sync\/http\.ts/)
await allows(inPages, 'import type { It } from \'./asked\'\nexport type Its = It[]')

await allows('apps/extension/src/open.ts', 'chrome.tabs.create({ url })\nwindow.open(url)\nopen(url)')
await refuses('apps/extension/src/open.ts', 'new RTCPeerConnection()', 'no-restricted-syntax', /WebRTC/)
for (const file of [app, web, shared]) {
  await allows(file, 'fetch(\'/public-suffixes.txt\')')
  await refuses(file, 'fetch(\'//example.com/public-suffixes.txt\')', 'no-restricted-syntax', /sync\/http\.ts/)
}
await allows('locals/app/src/sync/http.ts', 'fetch(address)')
await refuses('locals/app/src/sync/http.ts', 'window.open(address)', 'no-restricted-syntax', /src\/open\.ts/)

// The tests may do all of this.
await allows('apps/extension/test/some.test.ts', 'place.innerHTML = text\nwindow.open(address)')
