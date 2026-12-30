<script setup lang="ts">
import type { EntryView } from '../model'
import T from '../lib/T.vue'
import { Button } from '../parts'
import { address, entryName } from './texts'

/** Always says where: the address of the page that is open, with everything but `https://`. */
defineProps<{
  website: string
  entry: Pick<EntryView, 'name' | 'account'>
  /** It is being filled. */
  filling?: boolean
}>()
</script>

<!-- `bdi`, so that no address or name can change the order of what stands beside it. -->
<template>
  <Button class="w-full" :loading="filling">
    <span class="min-w-0">
      <T k="entry.fillOn" :v="{ website: address(website) }"><template #website="{ text }"><bdi dir="ltr">{{ text }}</bdi></template></T><span class="sr-only">: {{ [entryName(entry), entry.account].filter(Boolean).join(', ') }}</span>
    </span>
  </Button>
</template>
