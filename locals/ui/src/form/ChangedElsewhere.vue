<script setup lang="ts">
import type { EntryType } from '@y3p/core'
import type { ChangedField, FormValues } from '../model'
import { t } from '@local/locales'
import { computed, ref, watch } from 'vue'
import ColourName from '../entry/ColourName.vue'
import { Button, Dialog, RadioCard, RadioCards } from '../parts'
import Secret from '../vault/Secret.vue'
import { secretName, secretOf, valueText } from '../vault/texts'

/**
 * Fields of a form that somebody also changed elsewhere. The user picks one value for each: nothing is
 * chosen at first. Closing it goes back to the form, and nothing is saved.
 */
const { kind, fields } = defineProps<{
  name: string
  kind: EntryType
  fields: ChangedField[]
}>()
const emit = defineEmits<{
  /**
   * For each key, whose value stays. The app then saves the form with `theirs` as what it began with. A copied
   * password that does not stay becomes an earlier version: see `secretCopied` in `FormChanges`.
   */
  pick: [picks: Partial<Record<keyof FormValues, 'mine' | 'theirs'>>]
}>()
const open = defineModel<boolean>('open', { required: true })

const picks = ref<Partial<Record<keyof FormValues, 'mine' | 'theirs'>>>({})
watch(open, () => {
  picks.value = {}
})
const isDone = computed(() => fields.every(({ key }) => picks.value[key]))

const names = computed<Record<keyof FormValues, string>>(() => ({
  name: t('field.name'),
  account: t(kind === 'token'
    ? 'field.usedFor'
    : 'field.account'),
  secret: secretName(secretOf[kind]),
  algorithm: t('field.algorithm'),
  digits: t('field.digitsOfCode'),
  period: t('field.period'),
  websites: t('field.websites'),
  expiresOn: t('field.expiryDate'),
  icon: t('field.icon'),
  hue: t('field.colour'),
  notes: t('field.notes'),
  recoveryCodes: t('field.siteRecoveryCodes'),
}))
const isSecret = (key: keyof FormValues) => ['secret', 'notes', 'recoveryCodes'].includes(key)
/** The others have no earlier versions. */
const isLost = computed(() => fields.some(({ key }) => ![
  'secret',
  'notes',
  'recoveryCodes',
  'algorithm',
  'digits',
  'period',
].includes(key)))

const hueOf = (value: FormValues[keyof FormValues]) => value as number | null

function save() {
  emit('pick', { ...picks.value })
}
</script>

<template>
  <Dialog
    v-model:open="open"
    :title="name ? t('form.changedTitle', { name }) : t('form.changedTitleUnnamed')"
    :description="t('form.changedAbout')"
  >
    <section v-for="{ key, mine, theirs } in fields" :key="key">
      <h3 class="mb-2 font-650">
        {{ names[key] }}
      </h3>
      <RadioCards v-model="picks[key]" :label="names[key]" class="grid gap-2.5 sm:grid-cols-2">
        <RadioCard v-for="side in (['mine', 'theirs'] as const)" :key="side" :value="side" :label="side === 'mine' ? t('form.mine') : t('form.theirs')" class="bg-background!">
          <Secret v-if="isSecret(key)" :text="String(side === 'mine' ? mine : theirs)" :label="t(side === 'mine' ? 'form.mineOf' : 'form.theirsOf', { field: names[key] })" />
          <ColourName v-else-if="key === 'hue'" :hue="hueOf(side === 'mine' ? mine : theirs)" />
          <span v-else class="wrap-anywhere">{{ valueText(side === 'mine' ? mine : theirs, key) }}</span>
        </RadioCard>
      </RadioCards>
    </section>
    <p v-if="isLost" class="text-small text-muted-foreground">
      {{ t('form.valueLost') }}
    </p>
    <template #actions>
      <Button :disabled="!isDone" @click="save">
        {{ t('common.save') }}
      </Button>
      <Button kind="quiet" @click="open = false">
        {{ t('form.backToForm') }}
      </Button>
    </template>
  </Dialog>
</template>
