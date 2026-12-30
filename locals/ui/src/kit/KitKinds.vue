<script setup lang="ts">
import type { KitKind } from '@y3p/core'
import { t } from '@local/locales'
import { RadioCard, RadioCards } from '../parts'

/** The two kinds of kits, with what each is good for. */
const kind = defineModel<KitKind>({ required: true })
</script>

<template>
  <RadioCards v-model="kind" :label="t('common.recoveryKit')" class="grid gap-3.5">
    <RadioCard
      plain
      value="normal"
      :label="t('kit.normal')"
      :hint="t('kit.normalHint')"
    />
    <RadioCard
      plain
      value="strict"
      :label="t('kit.strict')"
      :hint="t('kit.strictHint')"
    />
  </RadioCards>
</template>
