<script setup lang="ts">
import type { EntryView } from '../model'
import type { FreshListProps } from './fresh'
import { t } from '@local/locales'
import { computed, nextTick, ref, useTemplateRef, watch } from 'vue'
import { nameOf } from '../compare/texts'
import { find } from '../entry/arrange'
import { address, spokenName } from '../entry/texts'
import Problem from '../lib/Problem.vue'
import Sheet from '../lib/Sheet.vue'
import { Button, Checkbox, Field, Input } from '../parts'
import { kindName } from '../vault/texts'

const { entries } = defineProps<FreshListProps>()
defineEmits<{ tick: [id: string, isDone: boolean], open: [id: string], visit: [address: string], back: [] }>()

function hint(entry: EntryView) {
  const kind = entry.kind
    ? kindName(entry.kind)
    : t('entry.newer')
  if (!entry.sitePasskey)
    return kind
  const passkey = t('sitePasskeys.inEntry')
  return entry.hasPassword
    ? `${passkey} · ${kind}`
    : passkey
}

const done = computed(() => new Set(entries.filter(entry => entry.isDone).map(entry => entry.id)))
// A tick changes the count straight away, but the order only on the next visit.
const atStart = done.value
const rank = { password: 0, code: 1, token: 2 }
const { compare } = new Intl.Collator(undefined, { numeric: true, sensitivity: 'base' })
const ordered = computed(() => entries.toSorted((a, b) =>
  Number(atStart.has(a.id)) - Number(atStart.has(b.id))
  || (a.kind ? rank[a.kind] : 3) - (b.kind ? rank[b.kind] : 3)
  || compare(a.name, b.name)
  || compare(a.account ?? '', b.account ?? '')))

const query = ref('')
const found = computed(() => find(ordered.value, entries.length > 10
  ? query.value
  : ''))
const batch = 50
const limit = ref(batch)
watch(query, () => limit.value = batch)
const list = useTemplateRef('list')
async function more() {
  const first = limit.value
  limit.value += batch
  await nextTick()
  list.value?.children[first]?.querySelector<HTMLElement>('[role=checkbox]')?.focus()
}
</script>

<template>
  <Sheet :title="t('fresh.websites')" :context="vault">
    <p>{{ entries.length ? t('fresh.how') : t('fresh.empty') }}</p>
    <div class="flex flex-wrap items-center justify-between gap-2">
      <Button kind="quiet" data-back :disabled="working" @click="$emit('back')">
        {{ t('common.back') }}
      </Button>
      <p role="status" class="font-650">
        {{ t('fresh.count', { done: done.size, all: entries.length }) }}
      </p>
    </div>
    <Problem :title="t('fresh.problem')" :text="problem" />
    <Field v-if="entries.length > 10" :label="t('fresh.search')">
      <Input v-model="query" type="search" />
    </Field>
    <p v-if="entries.length && !found.length" role="status">
      {{ t('fresh.noMatch') }}
    </p>
    <ul v-if="found.length" ref="list" class="border-t">
      <li v-for="entry in found.slice(0, limit)" :key="entry.id" class="flex flex-wrap items-center gap-x-3 gap-y-1 border-b py-3 look-compact:py-1.5">
        <Checkbox
          class="min-w-0 flex-1 basis-50"
          :label="nameOf(entry)"
          :hint="entry.hasRecoveryCodes ? `${hint(entry)}\n${t('fresh.newCodes')}` : hint(entry)"
          :model-value="done.has(entry.id)"
          @update:model-value="isDone => $emit('tick', entry.id, isDone)"
        />
        <Button kind="quiet" :aria-label="spokenName('open', entry)" :disabled="working" @click="$emit('open', entry.id)">
          {{ t('import.open') }}
        </Button>
        <div v-if="entry.websites.length" class="w-full flex flex-wrap gap-x-3 pl-7">
          <Button v-for="site in entry.websites" :key="site.address" kind="link" :aria-label="`${address(site.address)}, ${nameOf(entry)}`" :disabled="working" @click="$emit('visit', site.address)">
            <bdi>{{ address(site.address) }}</bdi>
          </Button>
        </div>
      </li>
    </ul>
    <Button v-if="found.length > limit" kind="quiet" class="justify-self-start" @click="more">
      {{ t('fresh.more') }}
    </Button>
  </Sheet>
</template>
