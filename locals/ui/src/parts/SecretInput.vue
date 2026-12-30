<script setup lang="ts">
import { t } from '@local/locales'
import { Eye, EyeOff } from '@lucide/vue'
import { useId } from 'vue'
import { useField } from '../lib/field'
import IconButton from './IconButton.vue'
import Input from './Input.vue'

/** A text field that hides its value until the eye beside it is pressed. */
defineOptions({ inheritAttrs: false })
const model = defineModel<string>({ default: '' })
/** So that a screen can hide it again by itself. */
const shown = defineModel<boolean>('shown', { default: false })

const field = useField()
const eye = useId()
</script>

<template>
  <div class="relative" :class="$attrs.class">
    <Input v-bind="{ ...$attrs, class: undefined }" v-model="model" :type="shown ? 'text' : 'password'" class="pr-ctl" />
    <IconButton
      :id="eye"
      :label="shown ? t('common.hide') : t('common.show')"
      :aria-labelledby="field && `${eye} ${field['aria-labelledby']}`"
      class="absolute inset-y-0 right-0 my-auto text-muted-foreground hover:text-foreground"
      @click="shown = !shown"
    >
      <EyeOff v-if="shown" />
      <Eye v-else />
    </IconButton>
  </div>
</template>
