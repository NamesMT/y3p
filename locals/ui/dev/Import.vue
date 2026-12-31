<script setup lang="ts">
import type { Component } from 'vue'
import type { CameraState, ImportParts, ReadProblem } from '../src/index'
import { computed, reactive, ref, shallowRef } from 'vue'
import { Button, Camera, CodeFrom, DrawBox, ImportDone, ImportFile, ImportPassword, ImportReview, ImportSources, PageParts, PickCode, PopupBox, ScanPage } from '../src/index'
import { bitwarden, camera, codes, few, hostile, many, passwords, rows, target, tokens, website, withPasswords } from './import-data'

// `import.html?screen=box` shows one screen, and without it there is a list of them. The tests change what a
// screen gets with `globalThis.give`, and `events` has what it gave back.

const states: CameraState[] = [
  'off',
  'asking',
  'on',
  'refused',
  'none',
  'inUse',
  'stopped',
]
const problems: ReadProblem[] = [
  'nothing',
  'noAccess',
  'notSetup',
  'notLink',
  'kit',
  'notKit',
  'repeated',
  'otherExport',
  'notPicture',
  'notBackup',
  'newer',
  'onlyForAccount',
  'damaged',
  'tooLarge',
  'slow',
  'failed',
  'unsupported',
  'noPage',
]
const parts: ImportParts = {
  scanned: [1, 3],
  count: 3,
}
const google = { what: 'google', context: 'Google Authenticator · Personal' }
const into = 'Personal'

const screens: Record<string, () => [Component, object]> = {
  'page-reading': () => [
    ScanPage,
    { problem: null },
  ],
  ...Object.fromEntries(([
    'nothing',
    'noAccess',
    'notSetup',
    'kit',
    'slow',
  ] as const).map(problem =>
    [
      `page-${problem}`,
      () => [
        ScanPage,
        { problem },
      ],
    ])),
  'box': () => [
    DrawBox,
    {
      into,
      picture: website(false),
    },
  ],
  'box-marked': () => [
    DrawBox,
    {
      into,
      picture: website(true),
    },
  ],
  'box-nothing': () => [
    DrawBox,
    {
      into,
      picture: website(false),
      problem: 'nothing',
    },
  ],
  'box-waiting': () => [
    DrawBox,
    { into, picture: null },
  ],
  'box-gone': () => [
    DrawBox,
    { into, picture: null, gone: true },
  ],
  'pick': () => [
    PickCode,
    { codes },
  ],
  ...Object.fromEntries(states.map(state =>
    [
      `camera-${state}`,
      () => [
        Camera,
        {
          ...google,
          state,
          stream: state === 'on'
            ? camera()
            : null,
        },
      ],
    ])),
  'camera-parts': () => [
    Camera,
    {
      ...google,
      state: 'on',
      stream: camera(),
      parts,
    },
  ],
  'camera-parts-off': () => [
    Camera,
    {
      ...google,
      state: 'stopped',
      parts,
      problem: 'otherExport',
    },
  ],
  ...Object.fromEntries(states.map(state => [
    `form-${state}`,
    () => [
      CodeFrom,
      {
        open: true,
        from: 'picture',
        camera: state,
        stream: state === 'on'
          ? camera()
          : null,
      },
    ],
  ])),
  'form-popup': () => [
    CodeFrom,
    { open: true, from: 'picture', inPopup: true },
  ],
  'form-popup-saved': () => [
    CodeFrom,
    {
      open: true,
      from: 'picture',
      inPopup: true,
      noCamera: true,
    },
  ],
  'camera-codes': () => [
    Camera,
    { what: 'codes', context: `Import into ${into}`, state: 'off' },
  ],
  'camera-kit': () => [
    Camera,
    { what: 'kit', context: 'Restore a backup', state: 'off' },
  ],
  ...Object.fromEntries(problems.map(problem =>
    [
      `problem-${problem}`,
      () => [
        Camera,
        { ...google, state: 'off', problem },
      ],
    ])),
  'sources': () => [
    ImportSources,
    { into },
  ],
  'file-2fas': () => [
    ImportFile,
    { into, source: '2fas' },
  ],
  'file-authenticator': () => [
    ImportFile,
    { into, source: 'authenticator', problem: 'notBackup' },
  ],
  'file-bitwarden': () => [
    ImportFile,
    { into, source: 'bitwarden', problem: 'onlyForAccount' },
  ],
  'file-passwords': () => [
    ImportFile,
    { into, source: 'passwords' },
  ],
  'file-y3p': () => [
    ImportFile,
    { into, source: 'y3p', problem: 'notBackup' },
  ],
  'password': () => [
    ImportPassword,
    { into, file: 'authenticator.json' },
  ],
  'password-wrong': () => [
    ImportPassword,
    { into, file: 'authenticator.json', wrong: true },
  ],
  'review': () => [
    ImportReview,
    {
      into,
      source: 'google',
      rows: few,
      parts: {
        scanned: [1, 2, 3],
        count: 3,
      },
    },
  ],
  'review-all': () => [
    ImportReview,
    { into, source: 'authenticator', rows },
  ],
  'review-passwords': () => [
    ImportReview,
    {
      into,
      source: 'passwords',
      rows: passwords,
      unread: ['folder', 'username2'],
    },
  ],
  'review-bitwarden': () => [
    ImportReview,
    {
      into,
      source: 'bitwarden',
      rows: bitwarden,
      unread: ['folders'],
    },
  ],
  'review-parts': () => [
    ImportReview,
    {
      into,
      source: 'google',
      rows: few,
      parts,
    },
  ],
  'review-locked': () => [
    ImportReview,
    {
      into,
      source: 'authenticator',
      rows: withPasswords(0),
      locked: 3,
    },
  ],
  'review-many': () => [
    ImportReview,
    { into, source: '2fas', rows: many },
  ],
  'review-hostile': () => [
    ImportReview,
    { into, source: '2fas', rows: hostile },
  ],
  'review-empty': () => [
    ImportReview,
    { into, source: '2fas', rows: [] },
  ],
  'review-failed': () => [
    ImportReview,
    {
      into,
      source: 'google',
      rows: few,
      problem: { text: 'There is no space left on this device.' },
    },
  ],
  'done': () => [
    ImportDone,
    {
      into,
      rows,
      added: [0, 1, 4],
      backedUp: false,
    },
  ],
  'done-parts': () => [
    ImportDone,
    {
      into,
      rows: few,
      added: [0, 1],
      parts,
      backedUp: false,
    },
  ],
  'done-saved': () => [
    ImportDone,
    {
      into,
      rows: few,
      added: [0, 1],
      backedUp: true,
    },
  ],
  'done-passwords': () => [
    ImportDone,
    {
      into,
      rows: passwords,
      added: [0, 1],
      backedUp: true,
    },
  ],
  'done-bitwarden': () => [
    ImportDone,
    {
      into,
      rows: bitwarden,
      added: [0, 1],
      backedUp: true,
    },
  ],
  'done-tokens': () => [
    ImportDone,
    {
      into,
      rows: tokens,
      added: [0],
      backedUp: true,
    },
  ],
  'done-many': () => [
    ImportDone,
    {
      into,
      rows: many,
      added: [0],
      backedUp: false,
    },
  ],
}

const address = new URLSearchParams(location.search)
const name = ref(address.get('screen') ?? '')
/** So that a screen that is shown again starts anew */
const count = ref(0)
const shown = computed(() => screens[name.value]?.())
/** These are a part of the popup. `&popup` draws it around them. */
const inPopup: Component[] = [ScanPage, PickCode]
/** What the tests give instead */
const given = shallowRef({})
/** The events of the screens with their values, in their order */
const events = reactive<[string, unknown][]>([])
const names = [
  'again',
  'draw',
  'camera',
  'cameraStart',
  'cameraStop',
  'cancel',
  'read',
  'pick',
  'start',
  'stop',
  'picture',
  'link',
  'restart',
  'review',
  'back',
  'choose',
  'file',
  'open',
  'import',
  'restore',
  'password',
  'scan',
  'export',
]
const listeners = Object.fromEntries(names.map(name => [
  name,
  (value: unknown) => events.push([
    name,
    value instanceof File
      ? value.name
      : value ?? null,
  ]),
]))

Object.assign(globalThis, {
  events,
  screens: Object.keys(screens),
  give: (props: object) => {
    given.value = {
      ...given.value,
      ...props,
    }
  },
  target,
  rows,
  passwords,
  bitwarden,
  withPasswords,
  website,
  show: (screen: string) => {
    given.value = {}
    count.value++
    name.value = screen
  },
})
</script>

<template>
  <PageParts>
    <component :is="address.has('popup') ? PopupBox : 'main'" v-if="shown && inPopup.includes(shown[0])">
      <component :is="shown[0]" :key="`${name} ${count}`" v-bind="{ ...shown[1], ...given }" v-on="listeners" />
    </component>
    <component :is="shown[0]" v-else-if="shown" :key="`${name} ${count}`" v-bind="{ ...shown[1], ...given }" v-on="listeners" />
    <main v-else class="flex flex-wrap gap-2 p-6">
      <h1 class="w-full text-title font-650">
        Scanning and import
      </h1>
      <Button v-for="(_, screen) in screens" :key="screen" kind="quiet" @click="name = screen">
        {{ screen }}
      </Button>
    </main>
  </PageParts>
</template>
