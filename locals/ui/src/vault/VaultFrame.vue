<script setup lang="ts">
import type { EntryType } from '@y3p/core'
import type { FunctionalComponent, VNode } from 'vue'
import type { ListedVault, VaultView } from '../model'
import { t } from '@local/locales'
import { ChevronLeft, Lock, Settings, Trash2 } from '@lucide/vue'
import { computed, nextTick, useTemplateRef, watch } from 'vue'
import { backupText } from '../backup/texts'
import { kindsTitle } from '../entry/texts'
import { useNarrow } from '../lib/narrow'
import { numberIn } from '../lib/texts'
import { numberText, vaultName } from '../lock/texts'
import VaultShape from '../lock/VaultShape.vue'
import VaultState from '../lock/VaultState.vue'
import VaultSwitcher from '../lock/VaultSwitcher.vue'
import { Button, IconButton, Tooltip } from '../parts'
import SyncLine from '../sync/SyncLine.vue'
import { useKeptFocus } from './focus'

/**
 * The full page. The slot `notice` is a line above everything, `list` the column of entries, and the main
 * slot what is beside it: an entry, a form, the trash, or the lock screen. Without `list`, it has the room
 * of both. On a page that is less than 1024 px wide, the left column is a bar above them.
 *
 * On a narrow page, as on a phone, one thing has the screen: the list, or with `front` what else is beside it. The
 * list then gets `notices`, for the top of what it scrolls: above it, they would leave it no room.
 */
const { vaults, listed, current, front = null } = defineProps<{
  vaults: VaultView[]
  /** For the list of vaults, without the removed ones: also those that are still being opened */
  listed?: ListedVault[]
  /** The number of the vault that is shown. */
  current: number
  shows: EntryType | 'trash' | 'settings' | null
  /** `null` while the vault is locked. */
  counts: Record<EntryType | 'trash', number> | null
  /** `notice` already says that there is no backup. */
  saysBackup?: boolean
  /**
   * On a narrow page, the main slot has the screen. `page` gets a bar that leads back, and `own` has a way back itself.
   * The list can stay in its slot, and keeps its place until it is seen again.
   */
  front?: 'page' | 'own' | null
}>()
defineEmits<{
  vault: [number: number]
  show: [what: EntryType | 'trash' | 'settings']
  lock: []
  backup: []
  /** The line about sync asks for something. */
  sync: []
  /** Only on a narrow page: out of what is in front of the list */
  back: []
}>()
const slots = defineSlots<{
  notice?: () => VNode[]
  list?: (props: { notices: FunctionalComponent | undefined }) => unknown
  default?: () => unknown
}>()

const isNarrow = useNarrow()
const Notices: FunctionalComponent = () => slots.notice?.()

const own = computed((): ListedVault[] => listed ?? vaults.filter(({ removed }) => !removed))
const vault = computed(() => vaults.find(({ number }) => number === current))
/** The menu of the bar shows the current one. If that was removed, the buttons stay. */
const hasMenu = computed(() => own.value.some(({ number }) => number === current))

const kinds = computed(() => (['code', 'password', 'token'] as const).map(value => ({
  value,
  label: kindsTitle(value),
})))
const sections = computed(() => [
  ...kinds.value,
  {
    value: 'trash' as const,
    label: t('trash.title'),
  },
])

const root = useTemplateRef('root')
const { main: focusMain } = useKeptFocus(root, isNarrow)
/** For the Undo of a toast: the app calls it in the next tick, when the entry is there again. */
defineExpose({ focusMain })

// What has the focus disappears with the list. Afterwards, the row that was opened gets it.
watch(() => isNarrow.value && front !== null, async (isInFront) => {
  await nextTick()
  if (!isInFront) {
    root.value?.querySelector<HTMLElement>('[data-current] [data-open]')?.focus({ preventScroll: true })
    return
  }
  scrollTo(0, 0)
  const main = root.value?.querySelector('main')
  // A form or the settings have done it themselves.
  if (!main?.contains(document.activeElement))
    main?.querySelector('h2')?.focus()
})

const item = 'min-h-9 look-compact:min-h-7 flex cursor-pointer items-center justify-between gap-1.5 border rounded-ctl px-2 py-1 text-left wrap-anywhere focus-visible:-outline-offset-2'
const plain = 'border-transparent hover:bg-background'
const chosen = 'border-foreground bg-foreground text-background forced-color-adjust-none focus-visible:outline-background'
</script>

<template>
  <div ref="root" class="min-h-dvh flex flex-col md:h-dvh" :class="$slots.list && !front && 'max-md:h-dvh'">
    <header>
      <h1 class="sr-only">
        {{ vault ? t('page.heading', { vault: vaultName(vault) }) : 'y3p' }}
      </h1>
      <slot v-if="!isNarrow" name="notice" />
    </header>
    <nav v-if="isNarrow && front !== 'own'" :aria-label="t('page.nav')" class="sticky top-0 z-10 shrink-0 border-b bg-card pt-[env(safe-area-inset-top)]">
      <div class="flex items-center gap-0.5 py-0.5 pl-edge pr-1.5">
        <Button v-if="front" kind="link" class="mr-auto text-[length:var(--text)]! no-underline! -ml-2" data-back @click="$emit('back')">
          <ChevronLeft class="size-5" />{{ t('common.back') }}
        </Button>
        <!-- The lock screen has the name. -->
        <p v-else-if="!vault?.open" class="mr-auto text-title font-650 leading-tight">
          y3p
        </p>
        <template v-else>
          <div class="mr-auto min-w-0 py-1">
            <!-- A very long name scrolls. The free edge is for the mark of the focus. -->
            <div v-if="hasMenu" class="max-h-[4.5em] overflow-y-auto p-1 -m-1 font-650">
              <VaultSwitcher :vaults="own" :current="current" @switch="$emit('vault', $event)" />
            </div>
            <VaultState :vault="vault" :says-backup="saysBackup" @sync="$emit('sync')" @backup="$emit('backup')" />
          </div>
          <IconButton :label="t('trash.title')" @click="$emit('show', 'trash')">
            <Trash2 />
          </IconButton>
        </template>
        <IconButton v-if="!front" :label="t('settings.title')" @click="$emit('show', 'settings')">
          <Settings />
        </IconButton>
        <IconButton v-if="vault?.open" :label="t('common.lockVault', { vault: vaultName(vault) })" @click="$emit('lock')">
          <Lock />
        </IconButton>
      </div>
      <div v-if="!front && counts" class="flex flex-wrap px-1.5">
        <button
          v-for="{ value, label } in kinds"
          :key="value"
          type="button"
          :aria-current="shows === value"
          class="min-h-9 min-w-fit flex-1 cursor-pointer border-b-3 px-1.5 pointer-coarse:min-h-11 focus-visible:-outline-offset-2"
          :class="shows === value ? 'border-foreground font-650' : 'border-transparent text-muted-foreground'"
          @click="$emit('show', value)"
        >
          {{ label }} <span class="text-small font-normal">{{ numberIn(counts[value]) }}</span>
        </button>
      </div>
    </nav>
    <slot v-if="isNarrow && !front && !$slots.list" name="notice" />
    <div
      class="min-h-0 flex flex-1 flex-col md:(grid grid-rows-[auto_minmax(0,1fr)]) lg:grid-rows-[minmax(0,1fr)]"
      :class="$slots.list ? 'md:grid-cols-[minmax(0,1.07fr)_minmax(0,1fr)] lg:grid-cols-[max(158px,10rem)_minmax(0,1.07fr)_minmax(0,1fr)]' : 'lg:grid-cols-[max(158px,10rem)_minmax(0,1fr)]'"
    >
      <nav v-if="!isNarrow" :aria-label="t('page.nav')" class="flex flex-wrap items-center gap-0.5 bg-card px-2.5 py-2 max-lg:(col-span-full border-b) lg:(flex-col flex-nowrap items-stretch overflow-y-auto py-3.75)">
        <p class="mx-2 mb-1 text-small text-muted-foreground max-lg:hidden" aria-hidden="true">
          {{ t('page.vaults') }}
        </p>
        <Tooltip v-for="one in own" :key="one.number" :text="vaultName(one)" is-label>
          <button
            type="button"
            :disabled="one.isOpening"
            :aria-current="one.number === current"
            :class="[item, hasMenu && 'max-lg:hidden', one.number === current ? 'border-input font-650' : plain, one.isOpening && 'text-muted-foreground']"
            @click="$emit('vault', one.number)"
          >
            <VaultShape v-if="!one.name && own.length > 1" class="size-3 shrink-0" :number="one.number" />
            <bdi class="min-w-0 flex-1 truncate">{{ vaultName(one) }}</bdi>
            <span v-if="one.name && own.length > 1" class="flex shrink-0 items-center gap-1 text-small text-muted-foreground font-normal">
              <VaultShape :number="one.number" class="size-2.5" />{{ numberText(one.number) }}
            </span>
            <template v-if="!one.open && !one.isOpening">
              <Lock class="size-4 shrink-0" />
              <span class="sr-only">{{ t('page.locked') }}</span>
            </template>
          </button>
        </Tooltip>

        <div v-if="hasMenu" class="mr-2 max-w-full px-2 font-650 lg:hidden">
          <VaultSwitcher :vaults="own" :current="current" @switch="$emit('vault', $event)" />
        </div>

        <p class="mx-2 mb-1 mt-3 text-small text-muted-foreground max-lg:hidden" aria-hidden="true">
          {{ t('page.show') }}
        </p>
        <button
          v-for="{ value, label } in sections"
          :key="value"
          type="button"
          :aria-current="shows === value"
          :class="[item, shows === value ? chosen : plain]"
          @click="$emit('show', value)"
        >
          {{ label }}
          <span v-if="counts">{{ numberIn(counts[value]) }}</span>
        </button>

        <!-- Of a locked vault, nobody knows it. -->
        <div v-if="vault?.open" class="px-2 py-2 text-small text-muted-foreground max-lg:(order-last w-full flex flex-wrap items-center gap-x-3 py-0.5) lg:(mt-auto pb-2 pt-4)">
          <SyncLine v-if="vault.sync" :sync="vault.sync" class="lg:mb-1" @open="$emit('sync')" />
          <template v-if="!saysBackup">
            <p :class="vault.backup.state === 'none' && 'text-warning font-650'">
              {{ backupText(vault.backup) }}
            </p>
            <Button v-if="vault.backup.state !== 'fine' && vault.backup.state !== 'synced'" kind="link" class="text-foreground" @click="$emit('backup')">
              {{ vault.backup.state === 'none' ? t('page.backUp') : t('page.backUpAgain') }}
            </Button>
          </template>
        </div>
        <button v-if="vault?.open" type="button" class="max-lg:ml-auto" :class="[item, plain]" @click="$emit('lock')">
          {{ t('common.lockVault', { vault: vaultName(vault) }) }}
        </button>
        <button
          type="button"
          :aria-current="shows === 'settings'"
          :class="[item, shows === 'settings' ? chosen : plain]"
          @click="$emit('show', 'settings')"
        >
          {{ t('settings.title') }}
        </button>
      </nav>
      <section
        v-if="$slots.list"
        :role="isNarrow ? 'main' : undefined"
        :aria-label="t('page.entries')"
        class="min-h-0 min-w-0 flex flex-col max-md:flex-1 md:border-r"
        :class="front && 'max-md:hidden'"
      >
        <slot name="list" :notices="isNarrow && $slots.notice ? Notices : undefined" />
      </section>
      <main class="min-h-0 min-w-0 flex flex-col max-md:flex-1" :class="$slots.list && !front && 'max-md:hidden'">
        <slot />
      </main>
    </div>
  </div>
</template>
