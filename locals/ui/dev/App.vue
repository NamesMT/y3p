<script setup lang="ts">
import { Pencil } from '@lucide/vue'
import { ref } from 'vue'
import { Button, Checkbox, Field, IconButton, Input, Notice, PageParts, Progress, RadioCard, RadioCards, SecretInput, Select, Slider, Switch, Textarea } from '../src/index'

// The start page: links to all others, and every part in its states. The browser tests use it.

const name = ref('GitHub')
const key = ref('JBSW Y3DP')
const error = ref<string>()
const password = ref('correct horse')
const notes = ref('')
const shows = ref(true)
const separate = ref(false)
const kit = ref('normal')
const side = ref('current')
const time = ref('30')
const times = [
  { value: '0', label: 'Every time' },
  { value: '30', label: '30 minutes' },
]
const count = ref(20)
const loading = ref(false)
const clicks = ref(0)
const done = ref(2)

/** All other pages for developing. `vite.config.ts` has them too. */
const pages = {
  'daily.html': 'The popup, every day',
  'page.html': 'The full page',
  'setup.html': 'First run, kit and backup',
  'vaults.html': 'Comparing, vaults, keys and settings',
  'site-passkeys.html': 'Passkeys for websites',
  'locked.html': 'The extra lock of entries',
  'sync.html': 'Sync',
  'import.html': 'Scanning and import',
  'web.html': 'What only the web app says',
  'looks.html': 'Looks and colours',
  'popup.html': 'A popup made of parts',
}
/** Shows one of them in the same look. */
const show = (page: string) => location.assign(page + location.search)
</script>

<template>
  <PageParts>
    <main class="grid mx-auto max-w-240 gap-x-10 gap-y-5 p-6 md:grid-cols-2">
      <h1 class="text-title font-650 md:col-span-2">
        y3p interface
      </h1>
      <nav aria-label="Other pages" class="flex flex-wrap gap-x-5 gap-y-1 md:col-span-2">
        <Button v-for="(title, page) in pages" :key="page" kind="link" @click="show(page)">
          {{ title }}
        </Button>
      </nav>

      <section class="grid content-start gap-4">
        <div class="flex flex-wrap items-center gap-2">
          <Button id="main" :loading="loading" @click="clicks++">
            Save ({{ clicks }})
          </Button>
          <Button id="loading" kind="quiet" @click="loading = !loading">
            Loading
          </Button>
          <Button kind="danger">
            Discard
          </Button>
          <Button disabled kind="quiet">
            Original colours
          </Button>
          <Button kind="quiet">
            Allow filling GitHub on accounts.example.com?
          </Button>
          <Button kind="link">
            Use a recovery kit code
          </Button>
          <IconButton label="Edit" tooltip>
            <Pencil />
          </IconButton>
        </div>
        <Field id="name" label="Name">
          <Input v-model="name" />
        </Field>
        <Field id="key" label="Setup key" hint="The website shows it beside the QR code." :error="error">
          <Input v-model="key" @blur="error = key ? undefined : 'Type the setup key.'" />
        </Field>
        <Field id="password" label="Password">
          <SecretInput v-model="password" />
        </Field>
        <Field id="time" label="Ask again after">
          <Select v-model="time" :options="times" />
        </Field>
        <Field label="Notes">
          <Textarea v-model="notes" placeholder="Nothing here is hidden" />
        </Field>
        <Field id="length" :label="`Length: ${count} characters`">
          <Slider v-model="count" :min="8" :max="64" />
        </Field>
      </section>

      <section class="grid content-start gap-4">
        <Switch id="show" v-model="shows" label="Show all codes" hint="Off: codes stay hidden until you click the eye." />
        <Switch label="Lock with the screen" disabled />
        <Checkbox
          id="separate"
          v-model="separate"
          label="Set up a separate passwords vault next"
          hint="If codes and passwords share a vault, one password unlocks both."
        />
        <RadioCards id="kit" v-model="kit" label="Recovery kit" class="grid gap-3.5">
          <RadioCard plain value="normal" label="Normal · recommended" hint="The code opens a copy without your password." />
          <RadioCard plain value="strict" label="Strict" hint="You also need your master password." />
        </RadioCards>
        <RadioCards id="side" v-model="side" label="GitHub, password" class="grid grid-cols-2 gap-4">
          <RadioCard value="current" label="Keep current" hint="This device · 26 December">
            •••••••• <Button kind="link">
              Show
            </Button>
          </RadioCard>
          <RadioCard value="backup" label="Bring back" hint="Backup · 24 December">
            •••••••• <Button id="reveal" kind="link" @click="clicks++">
              Show
            </Button>
          </RadioCard>
        </RadioCards>
        <Notice title="Camera off">
          Chrome will ask for camera access when you start scanning.
          <template #actions>
            <Button>Start camera</Button>
          </template>
        </Notice>
        <Notice warning title="Changes not saved">
          There’s no space left on this device. Keep this tab open while you free space.
          <template #actions>
            <Button>Try again</Button>
          </template>
        </Notice>
        <Progress id="steps" steps label="Scanned" :value="done" :max="3" />
        <Progress id="progress" label="Copied" :value="done * 20" :max="60" />
        <Progress label="Reading" :value="null" :max="1" />
        <Button id="next" kind="quiet" class="justify-self-start" @click="done = (done + 1) % 4">
          Next
        </Button>
      </section>
    </main>
  </PageParts>
</template>
