<script setup lang="ts" generic="T extends string">
import { TabsContent, TabsList, TabsRoot, TabsTrigger } from 'reka-ui'

/** Tabs at the bottom, as in the popup. The slot is the content of the current one. */
defineProps<{ label: string, tabs: readonly { value: T, label: string }[] }>()
const model = defineModel<T>({ required: true })
</script>

<!-- The names stay whole at every text size. Above 30 px they grow no more, so that three fit into the popup. -->
<template>
  <TabsRoot v-model="model" class="min-h-0 flex flex-col">
    <TabsContent v-for="{ value } in tabs" :key="value" :value="value" class="min-h-0 flex-1 overflow-y-auto focus-visible:-outline-offset-2">
      <slot :tab="value" />
    </TabsContent>
    <TabsList :aria-label="label" class="flex flex-wrap border-t">
      <TabsTrigger
        v-for="{ value, label: name } in tabs"
        :key="value"
        :value="value"
        class="min-w-fit flex-1 cursor-pointer px-1 text-[min(1em,30px)] py-[calc(var(--ctl)/4)] text-muted-foreground wrap-anywhere data-[state=active]:(border-t-3 border-foreground pt-[calc(var(--ctl)/4-3px)] text-foreground font-650) focus-visible:-outline-offset-2"
      >
        {{ name }}
      </TabsTrigger>
    </TabsList>
  </TabsRoot>
</template>
