<script setup lang="ts">
import { useData } from 'vitepress'
import { computed, onMounted, onUnmounted, ref, useTemplateRef } from 'vue'

// What y3p does every day. Each entry plays a small drawn scene, one after the other until the user chooses one.
// The scenes only decorate: a screen reader hears the texts, and with reduced motion each scene stands at its end.

const { frontmatter } = useData()
/** `site.` of `site.csv`, or `demo.`: words of the app itself, from `config.ts` */
const t = (key: string): string => frontmatter.value.texts[key]

/** How long each step of a scene lasts, in milliseconds. The last one is what stands without motion. */
const scenes = {
  copy: [700, 800, 1100, 900, 1300, 2000],
  fill: [900, 350, 350, 700, 2600],
  // From the icon beside the field: make a password, save it, and fill it in.
  generate: [
    800,
    800,
    350,
    900,
    500,
    500,
    900,
    350,
    1100,
    350,
    1000,
    350,
    2400,
  ],
  // Unlock y3p with the device, then approve a sign-in to a website in y3p.
  passwordless: [
    750,
    850,
    350,
    1450,
    1700,
    950,
    850,
    400,
    900,
    950,
    450,
    2300,
  ],
  keyboard: [
    900,
    300,
    300,
    600,
    1000,
    1300,
    1100,
    1500,
    500,
    2600,
  ],
  scan: [700, 700, 1700, 1100, 500, 2200],
  devices: [800, 1000, 1000, 1000, 2200],
  moveIn: [700, 650, 650, 650, 650, 2400],
  offline: [900, 1300, 1300, 1100, 1300, 2000],
  strong: [700, 450, 450, 900, 1100, 2200],
  // First with a normal kit, then with a strict one
  restored: [
    900,
    900,
    1000,
    900,
    2200,
    700,
    700,
    800,
    900,
    900,
    2600,
  ],
}
type Scene = keyof typeof scenes
const names = Object.keys(scenes) as Scene[]

const chosen = ref<Scene>('copy')
const step = ref(scenes.copy.length - 1)
const isMoving = ref(false)
/** Until the user chooses a scene, the next one follows. */
let isTour = true
let timer: ReturnType<typeof setTimeout> | undefined

function next() {
  timer = setTimeout(() => {
    if (step.value < scenes[chosen.value].length - 1) {
      step.value++
    }
    else {
      if (isTour)
        chosen.value = names[(names.indexOf(chosen.value) + 1) % names.length]!
      step.value = 0
    }
    next()
  }, scenes[chosen.value][step.value])
}
function stop() {
  clearTimeout(timer)
  isMoving.value = false
}
function play() {
  stop()
  isMoving.value = true
  next()
}

const prefersStill = () => matchMedia('(prefers-reduced-motion: reduce)').matches
/** The user stopped it, or never wants motion. */
let isHeld = false
function choose(name: Scene) {
  isTour = false
  chosen.value = name
  if (isHeld) {
    step.value = scenes[name].length - 1
    return
  }
  step.value = 0
  play()
}
function toggle() {
  isHeld = isMoving.value
  if (isHeld)
    return stop()
  if (step.value === scenes[chosen.value].length - 1)
    step.value = 0
  play()
}

const tabs = useTemplateRef<HTMLButtonElement[]>('tabs')
function move(event: KeyboardEvent) {
  const by = {
    ArrowDown: 1,
    ArrowRight: 1,
    ArrowUp: -1,
    ArrowLeft: -1,
  }[event.key]
  if (!by)
    return
  event.preventDefault()
  const index = (names.indexOf(chosen.value) + by + names.length) % names.length
  choose(names[index]!)
  tabs.value![index]!.focus()
}

const stage = useTemplateRef<HTMLElement>('stage')
let observer: IntersectionObserver | undefined
onMounted(() => {
  isHeld = prefersStill()
  observer = new IntersectionObserver(([entry]) => {
    if (isHeld)
      return
    if (!entry!.isIntersecting)
      return stop()
    if (!isMoving.value) {
      step.value = 0
      play()
    }
  }, { threshold: 0.35 })
  observer.observe(stage.value!)
})
onUnmounted(() => {
  observer?.disconnect()
  stop()
})

const entries = [
  {
    name: 'GitHub',
    account: 'alex@example.com',
    tile: 'G',
    colour: '#59636e',
  },
  {
    name: 'Cloudflare',
    account: 'alex@example.com',
    tile: 'C',
    colour: '#c44c12',
  },
  {
    name: 'Discord',
    account: 'alex',
    tile: 'D',
    colour: '#8a45c9',
  },
  {
    name: 'Fastmail',
    account: 'alex',
    tile: 'F',
    colour: '#33803a',
  },
  {
    name: 'Google',
    account: 'alex@example.com',
    tile: 'G',
    colour: '#2f6fe0',
  },
]
const phrases = ['tulip-gravel-anchor-violin-acorn', 'cactus-velvet-canyon-breeze-pebble', 'harvest-lantern-saddle-unicorn-cobweb']
const phrase = computed(() => phrases[Math.min(Math.max(step.value - 1, 0), 2)])
const made = ['mV7#qRt2!xLp9Wz4', 'Kd5?hNw8$bYc3Fj6', 'Tg9!sXe4&uPa7Mr2']
const password = computed(() => made[Math.min(Math.max(step.value - 3, 0), 2)])
const logins = [
  {
    name: 'Shop',
    account: 'alex@example.com',
    tile: 'S',
    colour: '#0f766e',
  },
  {
    name: 'My bank',
    account: 'alex',
    tile: 'B',
    colour: '#2f6fe0',
  },
  {
    name: 'Mail',
    account: 'alex@example.com',
    tile: 'M',
    colour: '#c44c12',
  },
]
/** Of `entries`, before and after they change */
const codes = [
  [
    '517 208',
    '482 913',
    '075 264',
    '918 330',
  ],
  [
    '664 391',
    '731 046',
    '360 582',
    '204 719',
  ],
]
const sources = [
  'Google Authenticator',
  '2FAS',
  'authenticator.cc',
  'Bitwarden',
  'CSV',
]

/** Where getting a vault back is: `at` counts what is there of the file, the kit and, with a strict kit, the password. */
const way = computed(() => {
  const isStrict = step.value >= 5
  const at = isStrict
    ? step.value - 5
    : step.value
  const needs = isStrict
    ? 3
    : 2
  return {
    isStrict,
    at,
    isOpen: at > needs,
    isBack: at > needs + 1,
  }
})

/** Which entries the list of a scene shows, and which of them has just come. */
const listed = computed(() => ({
  copy: entries.slice(0, 4),
  fill: [],
  generate: step.value >= 10
    ? logins.slice(0, 1)
    : [],
  passwordless: step.value >= 4
    ? entries.slice(0, 3)
    : [],
  // Those with a “g”, once it is typed
  keyboard: entries.filter(({ name }) => step.value >= 5
    ? /g/i.test(name)
    : name !== 'Fastmail'),
  scan: step.value >= 5
    ? entries.slice(0, 4)
    : entries.slice(1, 4),
  devices: entries.slice(0, 3),
  moveIn: entries.slice(0, Math.min(step.value, 4)),
  offline: step.value >= 3
    ? entries.slice(0, 4)
    : entries.slice(1, 4),
  strong: step.value >= 5
    ? logins
    : logins.slice(1),
  restored: way.value.isBack
    ? entries.slice(0, 4)
    : [],
}[chosen.value]))

/** Where the mouse is in each step, in `em` of the stage */
const mouse = computed(() => ({
  copy: [
    [30, 37],
    [20, 11],
    [20, 11],
    [47, 21],
    [47, 21],
    [54, 34],
  ],
  fill: null,
  generate: [
    [46, 37],
    [29, 24.8],
    [29, 24.8],
    [40, 34],
    [40, 34],
    [40, 34],
    [47, 23.4],
    [47, 23.4],
    [47, 31.7],
    [47, 31.7],
    [46, 16],
    [46, 16],
    [52, 36],
  ],
  passwordless: [
    [50, 36],
    [35, 29],
    [35, 29],
    [50, 36],
    [50, 36],
    [54, 36],
    [48, 26],
    [48, 26],
    [48, 26],
    [19, 32],
    [19, 32],
    [54, 36],
  ],
  keyboard: null,
  scan: [
    [44, 37],
    [56.2, 4.8],
    [56.2, 4.8],
    [52, 32.5],
    [52, 32.5],
    [44, 37],
  ],
  devices: null,
  moveIn: null,
  offline: null,
  strong: [
    [56, 33],
    [56, 33],
    [56, 33],
    [36, 21.5],
    [36, 21.5],
    [56, 33],
  ],
  restored: null,
}[chosen.value]?.[step.value]))
const isPressed = computed(() => (chosen.value === 'copy' && step.value === 2)
  || (chosen.value === 'generate' && [2, 7, 9, 11].includes(step.value))
  || (chosen.value === 'passwordless' && [2, 7, 10].includes(step.value))
  || (chosen.value === 'scan' && [2, 4].includes(step.value))
  || (chosen.value === 'strong' && step.value === 4))

/** The keys below a scene, and the steps in which each is down */
const keys = computed(() => ({
  fill: [
    { key: 'Alt', from: 1, to: 3 },
    { key: 'Shift', from: 2, to: 3 },
    { key: 'F', from: 3, to: 3 },
  ],
  keyboard: [
    { key: 'Alt', from: 1, to: 3 },
    { key: 'Shift', from: 2, to: 3 },
    { key: 'F', from: 3, to: 3 },
    {
      key: 'G',
      from: 5,
      to: 5,
      isNext: true,
    },
    { key: '↓', from: 6, to: 6 },
    { key: 'Enter', from: 7, to: 7 },
    { key: 'Enter', from: 8, to: 8 },
  ],
}[chosen.value as string]))
/** The row that Enter takes, or that was clicked */
const current = computed(() => {
  if (chosen.value === 'copy' && step.value >= 1 && step.value < 5)
    return 'GitHub'
  if (chosen.value === 'passwordless' && step.value >= 8)
    return 'GitHub'
  if (chosen.value === 'generate' && step.value >= 11)
    return 'Shop'
  if (chosen.value === 'keyboard' && step.value >= 5) {
    return step.value === 5
      ? 'GitHub'
      : 'Google'
  }
  return null
})
const isCopied = computed(() => chosen.value === 'copy'
  ? step.value >= 2
  : chosen.value === 'keyboard' && [7, 8].includes(step.value))

/** Looks like a QR code, and is none: no reader finds anything in it. */
const dots = Array.from({ length: 21 * 21 }, (_, index) => index).filter((index) => {
  const [x, y] = [
    index % 21,
    Math.floor(index / 21),
  ]
  const isCorner = (x < 8 && y < 8) || (x > 12 && y < 8) || (x < 8 && y > 12)
  return !isCorner && (x * 7 + y * 13 + x * y * 3) % 5 < 2
}).map(index => `M${index % 21} ${Math.floor(index / 21)}h1v1h-1z`).join('')
const corners = [
  [0, 0],
  [14, 0],
  [0, 14],
].map(([x, y]) => `M${x} ${y}h7v7h-7zM${x! + 1} ${y! + 1}v5h5v-5zM${x! + 2} ${y! + 2}h3v3h-3z`).join('')
</script>

<template>
  <div class="days">
    <div class="title">
      <h2>{{ t('site.everyDay') }}</h2>
      <button class="player" type="button" :aria-label="t(isMoving ? 'site.pauseScene' : 'site.playScene')" :title="t(isMoving ? 'site.pauseScene' : 'site.playScene')" @click="toggle">
        <svg viewBox="0 0 16 16" width="16" height="16" aria-hidden="true"><path :d="isMoving ? 'M5 3h2v10H5zM9 3h2v10H9z' : 'M5 3l8 5-8 5z'" /></svg>
      </button>
    </div>
    <div id="day-scene" ref="stage" class="stage" role="tabpanel" :aria-labelledby="`day-${chosen}`">
      <div :key="chosen" class="scene" :class="chosen" aria-hidden="true">
        <!-- A website -->
        <div v-if="['fill', 'generate', 'scan', 'keyboard'].includes(chosen)" class="window site">
          <p class="bar">
            <i /><i /><i /><span>{{ { keyboard: 'accounts.google.com', generate: 'shop.example' }[chosen as string] ?? 'github.com' }}</span>
          </p>
          <div v-if="chosen === 'keyboard'" class="digits">
            <span v-for="digit, index in '731046'" :key="index" :class="{ full: step >= 9 }">{{ step >= 9 ? digit : '' }}</span>
          </div>
          <div v-else-if="chosen === 'fill'" class="form">
            <em class="tile" :style="{ background: entries[0]!.colour }">G</em>
            <label>{{ t('demo.account') }}<span :class="{ full: step >= 4 }">{{ step >= 4 ? 'alex@example.com' : '' }}</span></label>
            <label>{{ t('demo.password') }}<span :class="{ full: step >= 4 }">{{ step >= 4 ? '••••••••••••••' : '' }}</span></label>
            <strong>{{ t('demo.signIn') }}</strong>
          </div>
          <div v-else-if="chosen === 'generate'" class="form">
            <em class="tile" :style="{ background: logins[0]!.colour }">S</em>
            <label>{{ t('demo.account') }}<span :class="{ full: step >= 12 }">{{ step >= 12 ? 'alex@example.com' : '' }}</span></label>
            <label>{{ t('demo.password') }}<span :class="{ full: step >= 12, focused: step < 12 }">{{ step >= 12 ? '••••••••••••••••' : '' }}</span></label>
            <svg class="quick" :class="{ hit: step === 2 }" viewBox="0 0 100 100"><path d="M29 28 50 56M73 20 37 80" /></svg>
            <strong>{{ t('demo.signIn') }}</strong>
          </div>
          <div v-else class="qr" :class="{ scanning: step === 2, found: step > 2 }">
            <svg viewBox="-1.5 -1.5 24 24"><path fill-rule="evenodd" :d="dots + corners" /></svg>
          </div>
        </div>

        <!-- y3p -->
        <div v-if="chosen !== 'fill'" class="window vault" :class="{ shown: step >= (chosen === 'generate' ? 3 : 4), swapped: chosen === 'restored' && way.isStrict, beside: chosen === 'passwordless' && step >= 5 }">
          <p class="head">
            <b v-if="chosen === 'passwordless'">y3p · {{ t('demo.vault') }}</b>
            <b v-else>{{ t(chosen === 'strong' || chosen === 'generate' ? 'demo.passwords' : 'demo.vault') }}</b>
            <svg v-if="chosen === 'scan'" class="icon" :class="{ hit: step === 2 }" viewBox="0 0 24 24"><path d="M4 8V5a1 1 0 0 1 1-1h3M16 4h3a1 1 0 0 1 1 1v3M20 16v3a1 1 0 0 1-1 1h-3M8 20H5a1 1 0 0 1-1-1v-3M8 12h8" /></svg>
            <span v-else-if="chosen === 'devices'" class="state" :class="{ on: step !== 1 }">{{ t('demo.synced') }}</span>
            <span v-else-if="chosen === 'offline' && (step === 0 || step >= 5)" class="state on">{{ t('demo.synced') }}</span>
          </p>
          <p v-if="chosen === 'offline'" class="note" :class="{ on: step >= 1 && step < 5 }">
            {{ t('demo.offline') }}
          </p>
          <p v-if="chosen === 'keyboard'" class="search">
            <svg class="icon" viewBox="0 0 24 24"><path d="M10.5 4a6.5 6.5 0 1 0 0 13 6.5 6.5 0 0 0 0-13zM15.5 15.5L20 20" /></svg><b>{{ step >= 5 ? 'g' : '' }}</b><s />
          </p>
          <div v-if="chosen === 'strong'" class="generator">
            <b>{{ phrase }}</b>
            <strong :class="{ hit: step === 4 }">{{ t('demo.use') }}</strong>
          </div>
          <div v-if="chosen === 'generate' && step < 8" class="generator">
            <span>{{ t('demo.generate') }}</span>
            <b>{{ password }}</b>
            <strong :class="{ hit: step === 7 }">{{ t('demo.use') }}</strong>
          </div>
          <div v-if="chosen === 'generate' && (step === 8 || step === 9)" class="form new">
            <label>{{ t('demo.account') }}<span>alex@example.com</span></label>
            <label>{{ t('demo.password') }}<span>••••••••••••••••</span></label>
            <strong>{{ t('demo.save') }}</strong>
          </div>
          <p v-if="chosen === 'restored' && !way.isBack" class="shut">
            <svg class="icon" viewBox="0 0 24 24"><path :d="way.isOpen ? 'M6 11h12v9H6zM8.5 11V7a3.5 3.5 0 0 1 6.8-1.2' : 'M6 11h12v9H6zM8.5 11V8a3.5 3.5 0 0 1 7 0v3'" /></svg>
          </p>
          <div v-if="chosen === 'passwordless' && step < 4" class="unlock">
            <svg class="icon print" :class="{ reading: step === 3 }" viewBox="0 0 32 32">
              <path d="M4 11a13 13 0 0 1 25 5M3 16q0 4-1 5M6 24q1-3 1-8a9 9 0 0 1 18 0q0 6 3 9M10 27q2-5 1-11a5 5 0 0 1 10 0q0 8 3 12M16 16q0 8-2 13M18 25l1 4" />
            </svg>
            <strong :class="{ hit: step === 2 }">{{ t('demo.unlock') }}</strong>
          </div>
          <TransitionGroup name="row" tag="div" class="list">
            <p v-for="(entry, index) in listed" v-show="chosen !== 'devices' || index > 0 || step >= 1" :key="entry.name" class="row" :class="{ chosen: entry.name === current }">
              <em class="tile" :style="{ background: entry.colour }">{{ entry.tile }}</em>
              <span><b>{{ entry.name }}</b><small>{{ entry.account }}</small></span>
              <strong v-if="entry.name === current && isCopied">{{ t('demo.copied') }}</strong>
              <svg v-else-if="chosen === 'passwordless' && index === 0" class="icon" viewBox="0 0 24 24"><path d="M11 10a5.5 5.5 0 1 1 3 3L11 16H8v3H5v2H2v-3zM17 7h.1" /></svg>
              <i v-else-if="chosen === 'offline'" class="code">{{ codes[step >= 2 ? 1 : 0]![entries.findIndex(({ name }) => name === entry.name)] }}</i>
              <i v-else class="code">••• •••</i>
            </p>
          </TransitionGroup>
          <Transition name="card">
            <div v-if="chosen === 'keyboard' && (step === 7 || step === 8)" class="card">
              <b>accounts.google.com</b>
              <strong :class="{ hit: step === 8 }">{{ t('demo.allowAndFill') }}</strong>
            </div>
          </Transition>
          <Transition name="card">
            <div v-if="chosen === 'scan' && (step === 3 || step === 4)" class="card">
              <p class="row">
                <em class="tile" :style="{ background: entries[0]!.colour }">G</em>
                <span><b>GitHub</b><small>alex@example.com</small></span>
              </p>
              <strong :class="{ hit: step === 4 }">{{ t('demo.save') }}</strong>
            </div>
          </Transition>
          <Transition name="card">
            <div v-if="chosen === 'passwordless' && step >= 8 && step < 11" class="card">
              <b>github.com</b>
              <span>alex@example.com</span>
              <strong :class="{ hit: step === 10 }">{{ t('demo.signIn') }}</strong>
            </div>
          </Transition>
          <p v-if="chosen === 'moveIn'" class="done" :class="{ on: step >= 5 }">
            {{ t('demo.imported') }}
          </p>
        </div>

        <Transition name="card">
          <div v-if="chosen === 'passwordless' && step >= 5" class="window site">
            <p class="bar">
              <i /><i /><i /><span>github.com</span>
            </p>
            <div class="account">
              <em class="tile" :style="{ background: entries[0]!.colour }">G</em>
              <b>GitHub</b>
              <strong v-if="step < 11" :class="{ hit: step === 7 }">{{ t('demo.withPasskey') }}</strong>
              <p v-else class="signed">
                <svg class="icon" viewBox="0 0 24 24"><path d="M4 12l5 5L20 6" /></svg>
                alex@example.com
              </p>
            </div>
          </div>
        </Transition>

        <!-- The box for a code, on a website -->
        <div v-if="chosen === 'copy'" class="window code-box">
          <p class="bar">
            <i /><i /><i /><span>github.com</span>
          </p>
          <div class="digits">
            <span v-for="digit, index in '482913'" :key="index" :class="{ full: step >= 4 }" :style="{ transitionDelay: `${index * 45}ms` }">{{ step >= 4 ? digit : '' }}</span>
          </div>
          <p class="clip" :class="{ on: step >= 2, empty: step >= 5 }">
            <svg class="icon" viewBox="0 0 24 24"><path d="M9 4h6v3H9zM9 5H6v15h12V5h-3" /></svg><s /><b>482 913</b>
          </p>
        </div>

        <p v-if="keys" class="keys">
          <kbd v-for="{ key, from, to, isNext }, index in keys" :key="index" :class="{ down: step >= from && step <= to, next: isNext }">{{ key }}</kbd>
        </p>

        <template v-if="chosen === 'devices'">
          <div class="way">
            <svg class="icon" viewBox="0 0 24 24"><path d="M5 4h14v7H5zM5 13h14v7H5zM8 7.5h.01M8 16.5h.01" /></svg>
            <svg class="parcel icon" :class="`at-${step}`" viewBox="0 0 24 24"><path d="M6 11h12v9H6zM8.5 11V8a3.5 3.5 0 0 1 7 0v3" /></svg>
          </div>
          <div class="window phone">
            <p class="head">
              <b>{{ t('demo.vault') }}</b>
            </p>
            <TransitionGroup name="row" tag="div" class="list">
              <p v-for="entry, index in listed" v-show="index > 0 || step >= 4" :key="entry.name" class="row">
                <em class="tile" :style="{ background: entry.colour }">{{ entry.tile }}</em>
                <span><b>{{ entry.name }}</b><small>{{ entry.account }}</small></span>
              </p>
            </TransitionGroup>
          </div>
        </template>

        <div v-if="chosen === 'offline'" class="net" :class="{ off: step >= 1 && step < 4 }">
          <svg class="icon" viewBox="0 0 24 24"><path d="M2.5 9a14 14 0 0 1 19 0M6 12.7a9 9 0 0 1 12 0M9.3 16.3a4 4 0 0 1 5.4 0M12 19.5h.01" /><path class="cut" d="M4 3l16 18" /></svg>
        </div>

        <div v-if="chosen === 'restored'" :key="String(way.isStrict)" class="things" :class="{ strict: way.isStrict }">
          <div class="thing file" :class="{ in: way.at >= 1, gone: way.isOpen }">
            <svg class="icon" viewBox="0 0 24 24"><path d="M6 3h8l4 4v14H6zM14 3v4h4M10 13h4v4h-4zM10.8 13v-1a1.2 1.2 0 0 1 2.4 0v1" /></svg><b>Personal.y3p</b>
          </div>
          <div class="thing kit" :class="{ in: way.at >= 2, gone: way.isOpen }">
            <svg viewBox="-1.5 -1.5 24 24"><path fill-rule="evenodd" :d="dots + corners" /></svg><b>{{ t(way.isStrict ? 'demo.strictKit' : 'demo.normalKit') }}</b>
          </div>
          <div v-if="way.isStrict" class="thing" :class="{ in: way.at >= 3, gone: way.isOpen }">
            <svg class="icon" viewBox="0 0 24 24"><path d="M2.5 7h19v10h-19zM7 12h.01M12 12h.01M17 12h.01" /></svg><b>{{ t('demo.masterPassword') }}</b>
          </div>
        </div>

        <ul v-if="chosen === 'moveIn'" class="sources">
          <li v-for="source, index in sources" :key="source" :class="{ gone: step > index }">
            {{ source }}<svg class="icon" viewBox="0 0 24 24"><path d="M5 13l4 4L19 7" /></svg>
          </li>
        </ul>

        <svg v-if="mouse" class="mouse" :class="{ pressed: isPressed }" :style="{ translate: `${mouse[0]}em ${mouse[1]}em` }" viewBox="0 0 24 24"><path d="M5 3l14 8-6 1.5L10 19z" /></svg>
      </div>
    </div>

    <div role="tablist" aria-orientation="vertical" :aria-label="t('site.everyDay')" @keydown="move">
      <button
        v-for="name in names" :id="`day-${name}`" :key="name" ref="tabs" type="button" role="tab" aria-controls="day-scene"
        :aria-selected="name === chosen" :tabindex="name === chosen ? 0 : -1" @click="choose(name)"
      >
        <b>{{ t(`site.${name}`) }}</b>
        <span><i>{{ t(`site.${name}About`) }}</i></span>
      </button>
    </div>
  </div>
</template>

<style scoped>
.days { display: grid; gap: 20px; }
h2 { font-size: 1.875rem; line-height: 1.2; font-weight: 700; letter-spacing: -0.01em; }
/* As high as with the longest hint, so that nothing below moves */
[role='tablist'] { display: grid; gap: 4px; min-height: 540px; align-content: start; margin-inline: -14px; }
[role='tab'] {
  padding: 10px 14px;
  border-radius: 14px;
  text-align: start;
  line-height: 1.5;
  color: var(--vp-c-text-2);
  transition: background 0.2s;
}
/* Only the chosen one shows its hint. */
[role='tab'] span { display: grid; grid-template-rows: 0fr; visibility: hidden; transition: grid-template-rows 0.3s, visibility 0.3s; }
[role='tab'] i { overflow: hidden; font-style: normal; }
[role='tab'][aria-selected='true'] span { grid-template-rows: 1fr; visibility: visible; }
[role='tab'] b { display: block; font-weight: 650; color: var(--vp-c-text-1); }
[role='tab']:hover { background: color-mix(in srgb, var(--shade) 50%, transparent); }
[role='tab'][aria-selected='true'] { background: var(--shade); box-shadow: inset 4px 0 var(--rust); }
button:focus-visible { outline: 3px solid var(--vp-c-text-1); outline-offset: 2px; }

/* Everything in it is in `em`, and 64em are its width. */
.stage { container-type: inline-size; overflow: hidden; border-radius: 28px; background: var(--shade); }
.scene { position: relative; height: 42em; font-size: 1.5625cqw; line-height: 1.3; animation: come 0.4s; }
@keyframes come { from { opacity: 0; } }
.scene b, .scene strong { font-weight: 650; }
.scene p, .scene ul { margin: 0; }
.scene em, .scene i { font-style: normal; }
.icon { width: 2.2em; height: 2.2em; fill: none; stroke: currentColor; stroke-width: 1.8; stroke-linecap: round; stroke-linejoin: round; }

.window {
  position: absolute;
  overflow: hidden;
  border: 1px solid var(--vp-c-border);
  border-radius: 1.8em;
  background: var(--vp-c-bg);
  box-shadow: 0 1.2em 3em #0000001f;
}
.bar { display: flex; align-items: center; gap: 0.6em; padding: 1em 1.4em; border-bottom: 1px solid var(--line); color: var(--vp-c-text-3); }
.bar i { width: 0.9em; height: 0.9em; border-radius: 50%; background: var(--vp-c-border); }
.bar span { margin-inline-start: 0.8em; font-size: 1.4em; }
.head { display: flex; align-items: center; justify-content: space-between; height: 4.8em; padding: 0 1.8em; border-bottom: 1px solid var(--line); }
.head b { font-size: 1.7em; }
.state { font-size: 1.3em; color: var(--vp-c-text-3); opacity: 0.35; transition: opacity 0.4s; }
.state.on { opacity: 1; }
.list { position: relative; padding: 0.8em; }
.row { display: flex; align-items: center; gap: 1.1em; padding: 0.9em 1em; border: 1px solid transparent; border-radius: 1.3em; transition: background 0.3s, border-color 0.3s; }
.row.chosen { border-color: var(--vp-c-border); background: var(--vp-c-bg-elv); }
.row > span { display: grid; flex: 1; min-width: 0; }
.row b { font-size: 1.5em; }
.row small { overflow: hidden; font-size: 1.25em; text-overflow: ellipsis; white-space: nowrap; color: var(--vp-c-text-3); }
.row strong { font-size: 1.35em; color: var(--vp-c-brand-1); }
.code { font-size: 1.5em; letter-spacing: 0.08em; }
.tile { display: grid; flex: none; place-items: center; width: 2.1em; height: 2.1em; border-radius: 0.6em; font-size: 1.6em; font-weight: 700; color: #fff; }
.row-enter-active { transition: opacity 0.5s, transform 0.5s; }
.row-enter-from { opacity: 0; transform: translateY(-1.6em) scale(0.96); }
/* Not over the lock */
.restored .row-leave-active { display: none; }
.row-move { transition: transform 0.5s; }

.copy .vault { inset: 4em auto auto 4em; width: 30em; height: 34em; }
.code-box { inset: 9em 4em auto auto; width: 23em; height: 24em; }
.digits { display: flex; justify-content: center; gap: 0.5em; margin-top: 3.4em; }
.digits span { display: grid; place-items: center; width: 1.45em; height: 1.9em; border: 1px solid var(--vp-c-border); border-radius: 0.35em; font-size: 2em; font-weight: 650; transition: border-color 0.2s, background 0.2s; }
.digits .full { border-color: var(--rust); background: var(--vp-c-brand-soft); }
.clip { position: relative; display: flex; align-items: center; justify-content: center; gap: 0.8em; margin-top: 4em !important; color: var(--vp-c-text-3); opacity: 0; transition: opacity 0.4s; }
.clip.on { opacity: 1; }
.clip b { font-size: 1.5em; transition: opacity 0.6s, filter 0.6s; }
.clip.empty b { opacity: 0; filter: blur(0.3em); }
.clip s { position: absolute; inset: auto 20% -1em; height: 0.4em; border-radius: 1em; background: var(--rust); transform-origin: left; }
.clip.on s { transform: scaleX(0); transition: transform 3.3s linear; }

.fill .site { inset: 3em 13em auto; height: 29em; }
.form { display: grid; gap: 1.3em; padding: 1.8em 5em; }
.form .tile { justify-self: center; }
.form label { display: grid; gap: 0.35em; font-size: 1.35em; color: var(--vp-c-text-2); }
.form label span { height: 2.4em; padding: 0.5em 0.8em; border: 1px solid var(--vp-c-border); border-radius: 0.6em; color: var(--vp-c-text-1); transition: background 0.3s, border-color 0.3s; }
.form .full { border-color: var(--rust); background: var(--vp-c-brand-soft); }
.form strong, .card strong, .passwordless strong { padding: 0.55em; border-radius: 0.7em; background: var(--rust); font-size: 1.4em; text-align: center; color: var(--vp-button-brand-text); }
.keys { position: absolute; inset: auto 0 2.4em; display: flex; justify-content: center; gap: 1em; }
kbd { padding: 0.35em 0.9em; border: 1px solid var(--vp-c-border); border-bottom-width: 0.25em; border-radius: 0.5em; background: var(--vp-c-bg-elv); font: 650 1.6em var(--vp-font-family-base); transition: transform 0.12s, background 0.12s, color 0.12s; }
kbd.down { transform: translateY(0.15em); border-bottom-width: 1px; background: var(--rust); color: var(--vp-button-brand-text); }
kbd.next { margin-inline-start: 1.2em; }

.generate .site { inset: 4em auto auto 3em; width: 30em; height: 32em; }
.generate .form { position: relative; padding: 2em 5.4em 2em 2.4em; }
.generate .new { padding: 2em 1.8em; }
.generate .focused { border-color: var(--rust); }
.quick { position: absolute; top: 16em; right: 2em; width: 2.6em; height: 2.6em; border-radius: 0.7em; background: #b9572f; fill: none; stroke: #fff1e8; stroke-width: 14; stroke-linecap: round; transition: transform 0.15s; }
.quick.hit { transform: scale(0.88); }
.generate .vault { inset: 7em 3em auto auto; width: 27em; height: 30em; opacity: 0; translate: 0 -1.2em; transition: opacity 0.2s, translate 0.2s; }
.generate .shown { opacity: 1; translate: 0; }
.generate .generator { padding: 2em 1.2em; gap: 1.6em; }
.generator span { font-size: 1.4em; font-weight: 650; }

.passwordless .vault { inset: 5em auto auto 17em; width: 30em; height: 32em; transition: translate 0.6s ease-in-out; }
.passwordless .beside { translate: -14em; }
.passwordless .site { inset: 7em 3em auto auto; width: 26em; height: 28em; }
.passwordless .card { text-align: center; }
.passwordless .card b, .account b { font-size: 1.7em; }
.passwordless .card span { font-size: 1.35em; }
.unlock, .account { display: grid; justify-items: center; align-content: center; gap: 1.2em; height: calc(100% - 4.8em); padding: 0 1.4em; }
.unlock strong, .account strong { display: grid; align-items: center; width: 100%; min-height: 3.7em; }
.print { width: 10em; height: 10em; stroke-width: 1.4; color: var(--vp-c-text-3); }
.reading { color: var(--vp-c-brand-1); stroke-dasharray: 100; animation: read 1.2s ease-out; }
@keyframes read { from { stroke-dashoffset: 100; } }
.account .tile { font-size: 2.6em; }
.signed { display: flex; align-items: center; gap: 0.5em; min-height: 3.7em; font-size: 1.4em; color: var(--vp-c-brand-1); animation: come 0.5s; }
.signed .icon { border-radius: 50%; padding: 0.4em; background: var(--vp-c-brand-soft); stroke-width: 3; }

.keyboard .site { inset: 2.4em 3em auto; height: 32em; }
.keyboard .digits { justify-content: start; margin: 9em 0 0 2.6em; }
.keyboard .vault { inset: 3.4em 4em auto auto; width: 28em; height: 31em; opacity: 0; translate: 0 -1.2em; transition: opacity 0.2s, translate 0.2s; }
.keyboard .shown { opacity: 1; translate: 0; }
.keyboard .card { bottom: 1em; }
.keyboard .card b { font-size: 1.4em; text-align: center; }
.search { display: flex; align-items: center; gap: 0.6em; height: 3.6em; margin: 0.8em 1.4em 0 !important; padding: 0 1em; border: 1px solid var(--rust); border-radius: 1em; }
.search .icon { width: 1.8em; height: 1.8em; color: var(--vp-c-text-3); }
.search b { font-size: 1.5em; }
.search s { width: 0.15em; height: 2em; margin-inline-start: -0.35em; background: var(--vp-c-text-1); }

.scan .site { inset: 5em auto auto 3em; width: 28em; height: 31em; }
.scan .vault { inset: 3em 3em auto auto; width: 27em; height: 36em; }
.qr { position: relative; width: 19em; margin: 2.8em auto; padding: 0.6em; border-radius: 1em; background: #fff; }
.qr svg { display: block; fill: #2b1a13; }
.qr::before { content: ''; position: absolute; inset: -0.7em; border: 0.35em solid var(--rust); border-radius: 1.6em; opacity: 0; transition: opacity 0.3s; }
.qr:is(.scanning, .found)::before { opacity: 1; }
.qr.scanning::after { content: ''; position: absolute; inset: 0 0 auto; height: 0.4em; border-radius: 1em; background: var(--rust); box-shadow: 0 0 1.6em 0.4em var(--rust); animation: scan 1.7s ease-in-out; }
@keyframes scan { 50% { top: calc(100% - 0.4em); } }
.icon.hit { color: var(--vp-c-brand-1); }
.card { position: absolute; inset: auto 1.4em 1.8em; display: grid; gap: 1em; padding: 1em; border: 1px solid var(--vp-c-border); border-radius: 1.5em; background: var(--vp-c-bg-elv); box-shadow: 0 0.8em 2em #0000001f; }
.card strong, .passwordless strong { transition: transform 0.15s; }
.card .hit, .passwordless .hit { transform: scale(0.96); }
.card-enter-active, .card-leave-active { transition: opacity 0.35s, transform 0.35s; }
.card-enter-from, .card-leave-to { opacity: 0; transform: translateY(2em); }

.devices .vault { inset: 7em auto auto 3em; width: 27em; height: 27em; }
.phone { inset: 5em 3em auto auto; width: 17em; height: 32em; border-width: 0.5em; border-radius: 3em; }
.phone .list { padding: 0.4em; }
.way { position: absolute; inset: 0 21em 0 31em; display: grid; place-items: center; }
.way > .icon:first-child { width: 5.5em; height: 5.5em; color: var(--vp-c-text-3); }
.way .parcel { position: absolute; width: 3.6em; height: 3.6em; padding: 0.7em; border-radius: 50%; background: var(--rust); color: var(--vp-button-brand-text); stroke-width: 2.4; opacity: 0; transition: translate 0.8s ease-in-out, opacity 0.3s; }
.parcel:is(.at-0, .at-1) { translate: -6em; }
.parcel.at-1, .parcel.at-2, .parcel.at-3 { opacity: 1; }
.parcel:is(.at-3, .at-4) { translate: 6em; }

.moveIn .vault { inset: 3em 4em auto auto; width: 29em; height: 36em; }
.sources { position: absolute; inset: 7.5em auto auto 4em; display: grid; gap: 1.6em; width: 22em; padding: 0; list-style: none; }
.sources li { display: flex; align-items: center; justify-content: space-between; padding: 0.8em 1.1em; border: 1px solid var(--vp-c-border); border-radius: 0.9em; background: var(--vp-c-bg); font-size: 1.5em; font-weight: 650; transition: translate 0.5s, background 0.5s, border-color 0.5s; }
.sources .icon { width: 1.4em; height: 1.4em; stroke-width: 3; color: var(--vp-c-brand-1); opacity: 0; transition: opacity 0.4s; }
.sources .gone { translate: 1.2em; border-color: transparent; background: transparent; }
.sources .gone .icon { opacity: 1; }
.done { position: absolute; inset: auto 0 1.4em; font-size: 1.5em; font-weight: 650; text-align: center; color: var(--vp-c-brand-1); opacity: 0; transition: opacity 0.4s; }
.done.on { opacity: 1; }

.offline .vault { inset: 3em 4em auto auto; width: 32em; height: 36em; }
.offline .code { letter-spacing: 0; font-weight: 650; }
.note { overflow: hidden; height: 0; padding: 0 1.4em; background: var(--vp-c-brand-soft); font-size: 1.3em; line-height: 2.6; white-space: nowrap; text-overflow: ellipsis; transition: height 0.3s; }
.note.on { height: 2.6em; }
.net { position: absolute; inset: 13em auto auto 7em; display: grid; place-items: center; width: 16em; height: 16em; border-radius: 50%; background: var(--vp-c-bg); color: var(--vp-c-brand-1); transition: color 0.3s; }
.net .icon { width: 9em; height: 9em; }
.net .cut { stroke-dasharray: 25; stroke-dashoffset: 25; transition: stroke-dashoffset 0.4s; }
.net.off { color: var(--vp-c-text-3); }
.net.off .cut { stroke-dashoffset: 0; }

.strong .vault { inset: 3em 12em auto; height: 36em; }
.generator { display: grid; gap: 1.2em; margin: 1.4em; padding: 1.6em 1.2em; border: 1px solid var(--vp-c-border); border-radius: 1.5em; background: var(--vp-c-bg-elv); text-align: center; }
.generator b { font-size: 1.6em; white-space: nowrap; }
.generator strong { padding: 0.55em; border-radius: 0.7em; background: var(--rust); font-size: 1.4em; color: var(--vp-button-brand-text); transition: transform 0.15s; }
.generator .hit { transform: scale(0.96); }

.restored .vault { inset: 3em 4em auto auto; width: 29em; height: 36em; transition: translate 0.6s ease-in-out; }
/* The other kit from the other side: another way, and not the same one again */
.restored .swapped { translate: -27em; }
.shut { position: absolute; inset: 11em 0 auto; display: grid; place-items: center; color: var(--vp-c-text-3); }
.shut .icon { width: 10em; height: 10em; stroke-width: 1.4; }
.things { position: absolute; inset: 0 auto 0 4em; display: grid; align-content: center; gap: 2.8em; }
.strict { inset: 0 4em 0 auto; gap: 1.8em; }
.thing { display: flex; align-items: center; gap: 1.2em; width: 22em; padding: 1.2em 1.4em; border: 1px solid var(--vp-c-border); border-radius: 1.5em; background: var(--vp-c-bg); opacity: 0; translate: -4em; transition: translate 0.5s, opacity 0.4s; }
.thing b { font-size: 1.5em; }
.thing svg { flex: none; width: 5.5em; height: 5.5em; }
.strict .thing { translate: 4em; }
.things .in { opacity: 1; translate: 0; }
.things .gone { translate: 1.2em; border-color: transparent; background: transparent; }
.strict .gone { translate: -1.2em; }
.kit svg { border-radius: 0.6em; background: #fff; fill: #2b1a13; }

.mouse { position: absolute; top: 0; left: 0; width: 3.4em; height: 3.4em; fill: #1d120d; stroke: #fff; stroke-width: 1.5; stroke-linejoin: round; transition: translate 0.6s ease-in-out, scale 0.12s; }
.mouse.pressed { scale: 0.8; }
.title { display: flex; align-items: center; justify-content: space-between; gap: 12px; }
.player { display: grid; flex: none; place-items: center; width: 40px; height: 40px; border-radius: 12px; color: var(--vp-c-text-3); }
.player:hover { background: var(--shade); color: var(--vp-c-text-1); }
.player svg { fill: currentColor; }

/* The list is long: the scene stays in sight. */
.stage { position: sticky; z-index: 1; top: calc(var(--vp-nav-height) + 12px); box-shadow: 0 -8px 0 12px var(--vp-c-bg); }
@media (min-width: 960px) {
  .days { grid-template: auto 1fr / 1fr 1.5fr; gap: 12px 48px; }
  .stage { grid-area: 1 / 2 / 3; align-self: start; top: calc(var(--vp-nav-height) + 32px); box-shadow: none; }
}
@media (prefers-reduced-motion: reduce) {
  .scene, .scene *, [role='tab'] span { animation: none !important; transition: none !important; }
}
</style>
