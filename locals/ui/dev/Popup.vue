<script setup lang="ts">
import { ChevronDown, Ellipsis, Lock, Plus, Trash2 } from '@lucide/vue'
import { computed, nextTick, ref } from 'vue'
import { AlertAction, AlertDialog, IconButton, Input, Menu, MenuChoice, MenuChoices, MenuItem, MenuSeparator, PageParts, Select, Switch, Tabs, toast } from '../src/index'
import Editor from './Editor.vue'
import Row from './Row.vue'

// All parts that open something, together in the popup. The browser tests use it.

const vault = ref('Personal')
const query = ref('')
const codes = ref(false)
const type = ref('codes')
const editing = ref(false)
const emptying = ref(false)
const ask = ref('30')
const times = [
  { value: '0', label: 'Every time' },
  { value: '5', label: '5 minutes' },
  { value: '30', label: '30 minutes' },
  { value: '60', label: '1 hour' },
  { value: '240', label: '4 hours' },
  { value: '1440', label: '1 day' },
]
const tabs = [
  { value: 'codes', label: 'Codes' },
  { value: 'passwords', label: 'Passwords' },
  { value: 'tokens', label: 'Tokens' },
]

const entries = ref([
  'GitHub',
  'Google',
  'Cloudflare',
  'Discord',
  'Mail',
  'Bank',
  'Shop',
  'Games',
  'Home',
  'Work',
])
const found = computed(() => entries.value.filter(name => name.toLowerCase().includes(query.value.toLowerCase())))

async function focusRow(index: number) {
  await nextTick()
  const buttons = document.querySelectorAll<HTMLElement>('#list li button:last-child')
  buttons[Math.min(index, buttons.length - 1)]?.focus()
}
function remove(name: string) {
  const before = entries.value
  const index = before.indexOf(name)
  entries.value = before.toSpliced(index, 1)
  focusRow(index)
  toast('Moved to trash', {
    label: 'Undo',
    run: () => {
      entries.value = before
      focusRow(index)
    },
  })
}
</script>

<template>
  <PageParts popup>
    <main class="h-[560px] w-[420px] flex flex-col">
      <h1 class="sr-only">
        Vault
      </h1>
      <header class="flex items-center gap-2 px-edge pt-2.5">
        <Menu>
          <template #trigger>
            <button id="vault" type="button" class="mr-auto min-w-0 inline-flex cursor-pointer items-center gap-1.25 rounded font-650">
              {{ vault }}
              <ChevronDown class="size-3.5" />
            </button>
          </template>
          <MenuChoices v-model="vault" label="Vault">
            <MenuChoice value="Personal">
              Personal
            </MenuChoice>
            <MenuChoice value="Work">
              Work
            </MenuChoice>
          </MenuChoices>
          <MenuSeparator />
          <MenuItem @select="toast('Not here')">
            <Plus />
            New vault
          </MenuItem>
        </Menu>
        <IconButton id="add" label="Add an entry" tooltip @click="editing = true">
          <Plus />
        </IconButton>
        <IconButton id="lock" label="Lock" tooltip>
          <Lock />
        </IconButton>
        <Menu align="end">
          <template #trigger>
            <IconButton id="options" label="Options" tooltip>
              <Ellipsis />
            </IconButton>
          </template>
          <MenuItem @select="editing = true">
            Add an entry
          </MenuItem>
          <MenuItem @select="emptying = true">
            Empty trash
          </MenuItem>
        </Menu>
      </header>
      <div class="px-edge pt-2">
        <Input id="find" v-model="query" type="search" placeholder="Search codes" aria-label="Search" />
      </div>
      <div class="flex items-center gap-4 px-edge py-2">
        <Switch v-model="codes" label="Codes" />
        <Select id="ask" v-model="ask" :options="times" aria-label="Ask again after" class="flex-1" />
      </div>
      <Tabs v-model="type" label="Show" :tabs="tabs" class="flex-1">
        <ul id="list" class="px-[calc(var(--edge)-8px)]">
          <Row v-for="name in found" :key="name" :name="name" :code="codes ? '123 456' : '••• •••'">
            <IconButton :label="`Delete ${name}`" @click="remove(name)">
              <Trash2 />
            </IconButton>
          </Row>
        </ul>
      </Tabs>
    </main>
    <Editor v-model:open="editing" />
    <AlertDialog v-model:open="emptying" title="Empty the trash?" description="This cannot be undone." cancel="Keep it">
      <template #actions>
        <AlertAction kind="danger">
          Empty trash
        </AlertAction>
      </template>
    </AlertDialog>
  </PageParts>
</template>
