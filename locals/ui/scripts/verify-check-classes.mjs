import assert from 'node:assert/strict'
import fs from 'node:fs'
import { tmpdir } from 'node:os'
import path from 'node:path'
import UnoCSS from '@unocss/vite'
import vue from '@vitejs/plugin-vue'
import { build } from 'vite'
import { unoConfig } from '../uno.config.ts'
import { checkClasses } from './check-classes.mjs'

const root = fs.realpathSync(fs.mkdtempSync(path.join(tmpdir(), 'y3p-classes-')))
let apps = 0

/** Builds an app of these files, beside the usual `main.ts`, and gives what the check found. */
async function check(files, include) {
  const app = path.join(root, `app-${apps++}`)
  const all = {
    'main.ts': `import { createApp } from 'vue'
import App from './App.vue'
import 'virtual:uno.css'

createApp(App).mount('#app')`,
    ...files,
  }
  for (const [name, text] of Object.entries(all)) {
    fs.mkdirSync(path.dirname(path.join(app, name)), { recursive: true })
    fs.writeFileSync(path.join(app, name), text)
  }
  const config = unoConfig(app)
  if (include) {
    config.content.pipeline.include = [
      path.join(app, include),
    ]
  }
  try {
    await build({
      root: app,
      configFile: false,
      logLevel: 'silent',
      plugins: [
        vue(),
        UnoCSS({ ...config, configFile: false }),
        checkClasses(),
      ],
      build: {
        rolldownOptions: {
          input: path.join(app, 'main.ts'),
        },
      },
    })
    return []
  }
  catch (error) {
    assert.match(error.message, /Wrong class names/, error.stack)
    return error.message.split('\n').filter(line => line.includes(app)).map(line => line.slice(line.indexOf(app) + app.length + 1)).sort()
  }
}

const cn = `export function cn(...inputs: unknown[]) {
  return inputs.filter(Boolean).join(' ')
}
`
const cva = `export function cva(base: string, options: object) {
  return (chosen: object) => [base, options, chosen].join(' ')
}
`

try {
  fs.symlinkSync(path.join(import.meta.dirname, '../node_modules'), path.join(root, 'node_modules'), 'junction')

  const right = {
    'lib/cn.ts': cn,
    'lib/cva.ts': cva,
    'lib/index.ts': `export * from './cn'
export { cva as cva } from './cva'
`,
    'tones.ts': `export const tones = { good: 'text-green-700', bad: 'text-red-700' } as const
export function toneOf(open: boolean) {
  if (open)
    return tones.good
  return 'text-blue-700'
}
`,
    'App.vue': `<script setup lang="ts">
import { computed } from 'vue'
import { cn, cva } from './lib'
import { toneOf, tones } from './tones'

const props = defineProps<{ class?: string, size?: 'large' | 'small', open: boolean, kind: 'good' | 'bad' }>()
const button = cva('rounded', {
  variants: { size: { large: 'p-4', small: ['p-1', 'text-xs'] }, off: { true: null } },
  compoundVariants: [{ size: 'large', class: 'font-bold' }],
  defaultVariants: { size: 'large' },
})
const edge = props.open ? 'border' : undefined
const ground = computed(() => props.open && 'bg-white')
</script>

<template>
  <main
    class="group/list hover:(underline p-2)
      2xl:p-1.5"
    :class="[size === 'large' ? 'flex' : 'grid', { 'w-1/2': open, italic: open }, edge]"
  >
    <p class="peer" :class="cn(button({ size, class: 'mt-1' }), ground, props.class)" />
    <p :class="tones[kind]" />
    <p :class="toneOf(open)" />
    <Transition enter-from-class="opacity-0">
      <p v-if="open" v-bind="{ class: 'ml-[3px]' }" />
    </Transition>
  </main>
</template>
`,
  }
  assert.deepEqual(await check(right), [])

  assert.deepEqual(await check({
    'lib/cn.ts': cn,
    'lib/cva.ts': cva,
    'tones.ts': `export const tones = { good: 'x-in-file' }
export const size = (open: boolean) => open ? 'x-in-function' : 'flex'
`,
    'App.vue': `<script setup lang="ts">
import { computed, version } from 'vue'
import { cn } from './lib/cn'
import { cva } from './lib/cva'
import { size, tones } from './tones'

const props = defineProps<{ open: boolean, width: number, look: string }>()
const button = cva('x-base', {
  variants: { size: { large: 'x-variant' } },
  compoundVariants: [{ size: 'large', class: 'x-compound' }],
})
const edge = props.open ? 'border' : 'x-constant'
const ground = computed(() => cn(props.open && 'x-computed'))
let changing = 'x-changing'
changing = 'flex'
const own = { class: 'x-property' }
</script>

<template>
  <main class="flex x-static" :class="open ? 'x-condition' : 'flex'">
    <p :class="[edge, { 'x-key': open, xword: open }]" />
    <p :class="cn('xsingle', ground, edge || 'x-or')" />
    <p :class="button({ size: 'large' })" v-bind="own" />
    <p :class="tones.good" />
    <p :class="size(open)" />
    <p class="hover:(flex x-group)" />
    <p :class="\`p-\${width}\`" />
    <p :class="'p-' + width" />
    <p :class="look" />
    <p :class="changing" />
    <p :class="version" />
    <Transition leave-to-class="x-transition">
      <p v-if="open" />
    </Transition>
  </main>
</template>
`,
  }), [
    'App.vue: `\'p-\' + width` is made of pieces. UnoCSS finds only whole class names',
    // eslint-disable-next-line no-template-curly-in-string
    'App.vue: `\`p-${width}\`` is made of pieces. UnoCSS finds only whole class names',
    'App.vue: `changing` cannot be followed. Write the class names here, in a constant, in cn() or in cva()',
    'App.vue: `look` cannot be followed. Write the class names here, in a constant, in cn() or in cva()',
    'App.vue: `version` cannot be followed. Write the class names here, in a constant, in cn() or in cva()',
    ...[
      'hover:x-group',
      'x-base',
      'x-compound',
      'x-computed',
      'x-condition',
      'x-constant',
      'x-key',
      'x-or',
      'x-property',
      'x-static',
      'x-transition',
      'x-variant',
      'xsingle',
      'xword',
    ].map(name => `App.vue: "${name}" is no class of UnoCSS`),
    'tones.ts: "x-in-file" is no class of UnoCSS',
    'tones.ts: "x-in-function" is no class of UnoCSS',
  ].sort())

  // Options of `cva` that are not written there
  assert.deepEqual(await check({
    'lib/cva.ts': cva,
    'options.ts': `export const imported = { variants: { size: { large: 'x-imported' } } }`,
    'App.vue': `<script setup lang="ts">
import { cva } from './lib/cva'
import { imported } from './options'

const options = { variants: { size: { large: 'x-constant' } } }
const key = 'variants'
cva('flex', options)
cva('flex', imported)
cva('flex', { ...options })
cva('flex', { [key]: { size: { large: 'x-computed' } } })
cva('flex', { variants: { size: { large: 'x-as-const' } } } as const)
cva('flex', { 'variants': { size: { large: 'x-quoted' } } })
cva('flex', { defaultVariants: {} })
cva('flex')
</script>

<template>
  <p class="flex" />
</template>
`,
  }), [
    ...[
      'options',
      'imported',
      '{ ...options }',
      `{ [key]: { size: { large: 'x-computed' } } }`,
      `{ variants: { size: { large: 'x-as-const' } } } as const`,
    ].map(options => `App.vue: \`${options}\` cannot be followed. Write the options of cva() as a plain object there`),
    'App.vue: "x-quoted" is no class of UnoCSS',
  ].sort())

  // Everywhere in a template, not only in `:class`
  assert.deepEqual(await check({
    'lib/cn.ts': cn,
    'App.vue': `<script setup lang="ts">
import { cn } from './lib/cn'

defineProps<{ list: number[] }>()
let last = ''
</script>

<template>
  <p v-for="it in [{ name: 1, class: 'x-for' }]" :key="it.name" :class="it.class" />
  <p v-if="cn('x-if')" @click="last = ''; last = cn('x-on')">
    {{ cn("x-text") }} {{ last }}
  </p>
  <p v-for="(it, index) in list" :key="index">{{ it }}</p>
</template>
`,
  }), ['x-for', 'x-if', 'x-on', 'x-text'].map(name => `App.vue: "${name}" is no class of UnoCSS`))

  // Right names, which UnoCSS never saw because of its settings. Only `flex-1` is in the CSS, not `flex`.
  assert.deepEqual(await check({
    'tones.ts': `export const tones = { good: 'flex', bad: 'pt-7' }`,
    'App.vue': `<script setup lang="ts">
import { tones } from './tones'

defineProps<{ kind: 'good' | 'bad' }>()
</script>

<template>
  <p class="flex-1" :class="tones[kind]" />
</template>
`,
  }, '**/*.vue'), [
    'tones.ts: "flex" is not in the built CSS',
    'tones.ts: "pt-7" is not in the built CSS',
  ])

  // What nothing uses yet is not in the CSS, but its names are checked.
  assert.deepEqual(await check({
    'App.vue': '<template><p class="flex" /></template>',
    'parts/Later.vue': '<template><p class="pt-7 x-later" /></template>',
    'parts/later.ts': `import { cn } from '../lib/cn'
export const later = () => cn('grid', 'x-too')`,
    'lib/cn.ts': cn,
  }), [
    'parts/Later.vue: "x-later" is no class of UnoCSS',
    'parts/later.ts: "x-too" is no class of UnoCSS',
  ])
}
finally {
  fs.rmSync(root, { recursive: true, force: true })
}
