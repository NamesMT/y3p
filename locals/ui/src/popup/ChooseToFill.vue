<script setup lang="ts">
import { t } from '@local/locales'
import { onMounted } from 'vue'
import { address } from '../entry/texts'
import { speak } from '../lib/speak'
import T from '../lib/T.vue'
import { Notice } from '../parts'

/** After "Fill with y3p" in the right-click menu: a click on an entry fills it, and does not copy. */
const { website } = defineProps<{
  /** The address of the page that is open */
  website: string
  /** No entry of the list is for this website. */
  noMatch?: boolean
}>()

onMounted(() => speak(t('popup.fillHint', {
  website: address(website),
})))
</script>

<template>
  <Notice class="mx-2 mt-1.5 mb-2">
    <p class="text-foreground font-650">
      <T k="popup.fillHint" :v="{ website: address(website) }">
        <template #website="{ text }">
          <bdi dir="ltr">{{ text }}</bdi>
        </template>
      </T>
    </p>
    <p v-if="noMatch" class="mt-1.25">
      {{ t('popup.fillHintNoMatch') }}
    </p>
  </Notice>
</template>
