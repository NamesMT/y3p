<script setup lang="ts">
import type { ListedVault } from '../model'
import { t } from '@local/locales'
import { ChevronDown } from '@lucide/vue'
import { computed } from 'vue'
import { Menu, MenuChoice, MenuChoices } from '../parts'
import { numberText, vaultName } from './texts'
import VaultShape from './VaultShape.vue'

/** The name of the current vault, and with two or more a menu to switch. */
const { vaults, current } = defineProps<{
  /** Those that can be opened, in their order */
  vaults: readonly ListedVault[]
  /** The number of the current one */
  current: number
  /** On the lock screen, as a part of the title */
  inTitle?: boolean
}>()
const emit = defineEmits<{ switch: [number: number] }>()

const vault = computed(() => vaults.find(({ number }) => number === current)!)

function choose(number: string | undefined) {
  if (Number(number) !== current)
    emit('switch', Number(number))
}
</script>

<template>
  <bdi v-if="vaults.length === 1" class="wrap-anywhere">{{ vaultName(vault) }}</bdi>
  <Menu v-else>
    <template #trigger>
      <button
        type="button"
        class="min-h-8 pointer-coarse:min-h-11 max-w-full inline-flex cursor-pointer items-center text-left"
        :class="inTitle ? 'gap-1.5 border-b-2 border-foreground [&_svg]:size-[0.7em]' : 'gap-1.75 rounded-sm [&_svg]:size-3.5'"
      >
        <span class="flex shrink-0 items-center gap-1" :class="!inTitle && 'text-small text-muted-foreground'">
          <VaultShape :number="current" class="shrink-0" :class="!inTitle && 'size-2.25!'" />
          <template v-if="!inTitle">{{ numberText(current) }}</template>
        </span>
        <bdi class="min-w-0 wrap-anywhere">{{ vaultName(vault) }}</bdi>
        <ChevronDown class="shrink-0" />
        <span class="sr-only">{{ t('lock.switch') }}</span>
      </button>
    </template>
    <MenuChoices :model-value="String(current)" :label="t('lock.vaults')" @update:model-value="choose">
      <MenuChoice v-for="{ number, name, open, isOpening } in vaults" :key="number" :value="String(number)" :disabled="isOpening">
        <span class="min-w-0 flex flex-1 items-center gap-2">
          <VaultShape :number="number" class="size-4 shrink-0" />
          <span v-if="name !== null" class="text-small text-muted-foreground">{{ numberText(number) }}</span>
          <bdi class="min-w-0">{{ vaultName({ name, number }) }}</bdi>
        </span>
        <span v-if="!isOpening" class="text-small text-muted-foreground font-normal">{{ t('lock.state', { state: open ? 'open' : 'locked' }) }}</span>
      </MenuChoice>
    </MenuChoices>
  </Menu>
</template>
