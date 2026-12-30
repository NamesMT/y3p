<script setup lang="ts">
import { Eye, Pencil } from '@lucide/vue'
import { ref } from 'vue'
import { Button, Checkbox, Field, IconButton, Input, Notice, RadioCard, RadioCards, SecretInput, Select, Slider, Switch, Tabs, Textarea } from '../src/index'
import Row from './Row.vue'

// Something of everything that a look changes.

const tab = ref('codes')
const tabs = [
  { value: 'codes', label: 'Codes' },
  { value: 'passwords', label: 'Passwords' },
]
const rows = [
  { name: 'GitHub', account: 'alex@example.com', code: '482 913' },
  { name: 'Google', account: 'alex@example.com', code: '909 071' },
  { name: 'Cloudflare', code: '111 740' },
]
</script>

<template>
  <div class="grid gap-4">
    <h2 class="text-title font-650">
      Personal
    </h2>
    <ul>
      <Row v-for="row in rows" :key="row.name" v-bind="row">
        <IconButton :label="`Show ${row.name}`">
          <Eye />
        </IconButton>
      </Row>
    </ul>
    <div class="flex flex-wrap items-center gap-2">
      <Button>Save</Button>
      <Button kind="quiet">
        Cancel
      </Button>
      <Button kind="danger">
        Discard
      </Button>
      <Button kind="link">
        Use a recovery kit code
      </Button>
      <IconButton label="Edit">
        <Pencil />
      </IconButton>
    </div>
    <Field label="Name" hint="As the website calls itself">
      <Input model-value="GitHub" />
    </Field>
    <Field label="Setup key" error="Type the setup key.">
      <Input />
    </Field>
    <Field label="Password">
      <SecretInput model-value="correct horse" />
    </Field>
    <Field label="Ask again after">
      <Select model-value="30" :options="[{ value: '30', label: '30 minutes' }]" />
    </Field>
    <Field label="Notes">
      <Textarea placeholder="Nothing here is hidden" />
    </Field>
    <Slider :model-value="20" aria-label="Length" />
    <Switch label="Show all codes" hint="Off: codes stay hidden." />
    <Switch model-value label="Lock with the screen" />
    <Checkbox model-value label="Separate passwords vault" />
    <RadioCards model-value="current" label="GitHub, password" class="grid gap-2">
      <RadioCard value="current" label="Keep current" hint="This device" />
      <RadioCard value="backup" label="Bring back" hint="Backup" />
    </RadioCards>
    <Notice warning title="Changes not saved">
      There’s no space left on this device.
    </Notice>
    <Tabs v-model="tab" label="Show" :tabs="tabs" />
  </div>
</template>
