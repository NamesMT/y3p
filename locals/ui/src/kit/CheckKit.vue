<script setup lang="ts">
import type { NewKitView } from '../model'
import { t } from '@local/locales'
import { computed, ref, useTemplateRef, watch } from 'vue'
import Problem from '../lib/Problem.vue'
import Sheet from '../lib/Sheet.vue'
import { Button, Field, Input } from '../parts'
import { groupsOf, symbolsOf } from './code'

/** Asks for one group of the kit, so that nobody goes on with a kit that they can't read. */
const { vault, kit, working = false } = defineProps<{ vault: string, kit: NewKitView, firstRun?: boolean, working?: boolean, problem?: string }>()
const emit = defineEmits<{ checked: [], back: [] }>()

const groups = computed(() => groupsOf(kit.code))
/** From 1. Another one each time that the kit was shown again. */
const asked = 1 + Math.floor(Math.random() * groups.value.length)

const typed = ref('')
/** What is wrong: the length, or the number of the group that it is. 0 is none of them. */
const wrong = ref<'length' | number>()
watch(typed, () => wrong.value = undefined)
const error = computed(() => {
  switch (wrong.value) {
    case undefined:
      return undefined
    case 'length':
      return t('kit.groupLength')
    case 0:
      return t('kit.wrongGroup', { number: asked, id: kit.id })
    default:
      return t('kit.otherGroup', { other: wrong.value, number: asked })
  }
})

const form = useTemplateRef('form')

function check() {
  if (working)
    return
  const symbols = symbolsOf(typed.value)
  if (symbols === groups.value[asked - 1])
    return emit('checked')
  wrong.value = symbols.length === 5
    ? groups.value.indexOf(symbols) + 1
    : 'length'
  form.value?.querySelector('input')?.focus()
}
</script>

<template>
  <Sheet :title="t('kit.check')" :context="firstRun ? t('start.step', { number: 3 }) : `${vault} · ${t('common.recoveryKit')}`">
    <p>{{ t('kit.find', { id: kit.id, vault, number: asked }) }}</p>
    <form ref="form" class="grid gap-4" novalidate @submit.prevent="check">
      <Field :label="t('kit.group', { number: asked, all: groups.length })" :error="error">
        <Input v-model="typed" />
      </Field>
      <Problem :title="t('kit.notNoted')" :text="problem" />
      <div class="mt-0.5 flex flex-wrap items-center gap-2.5">
        <Button type="submit" :loading="working">
          {{ t('kit.confirm') }}
        </Button>
        <Button kind="quiet" :disabled="working" data-back @click="$emit('back')">
          {{ t('kit.showAgain') }}
        </Button>
      </div>
    </form>
  </Sheet>
</template>
