<script setup lang="ts">
import type { StoreProblemView } from '../model'
import { t } from '@local/locales'
import { computed, ref } from 'vue'
import Problem from '../lib/Problem.vue'
import Sheet from '../lib/Sheet.vue'
import { dateText, listText, momentText } from '../lib/texts'
import { AlertAction, AlertDialog, Button, Notice } from '../parts'
import { storeTitle } from './texts'

/** Stands where the vault would be, until the user has chosen. The app saves nothing before that. */
const { vault, problem, working = false } = defineProps<{
  /** `null` for a problem of all vaults on this device */
  vault: string | null
  problem: StoreProblemView
  working?: boolean
  /** What went wrong in the last try. Nothing before each new one. */
  failure?: string
  /** Inside of a `PopupBox` or a `VaultFrame`, which are the `<main>` of the page */
  inside?: boolean
}>()
defineEmits<{
  /** Goes on with the second copy, or with the database. */
  take: [which: 'copy' | 'database']
  restore: []
  /** Opens the newest earlier copy of a missing vault. */
  earlier: []
  /** Only of a missing vault without a second copy */
  forget: []
  retry: []
  /** Shows the second copy, read-only. */
  read: []
  /** Makes a new database. */
  replace: []
}>()

/** Both states, the newer one first */
const states = computed(() => {
  if (!('database' in problem))
    return []
  const { database, copy, oldKey } = problem
  const isCopyFirst = problem.state === 'copyNewer'
  const found = [
    copy !== null && {
      which: 'copy' as const,
      name: t('compare.secondCopy'),
      at: copy,
      note: isCopyFirst
        ? t('compare.newest')
        : null,
      button: t('compare.useCopy'),
      isMain: isCopyFirst,
    },
    {
      which: 'database' as const,
      name: t('compare.database'),
      at: database,
      note: oldKey
        ? t('compare.oldKey', { key: oldKey })
        : null,
      button: t('compare.useDatabase'),
      isMain: copy === null,
    },
  ]
  return found.filter(state => !!state)
})

/** What is left of a missing vault, if not a second copy */
const rest = computed(() => {
  if (problem.state !== 'missing' || problem.copy)
    return null
  const { earlier, isDamaged } = problem
  if (earlier !== null) {
    return t(isDamaged ? 'compare.earlierDamaged' : 'compare.earlierLeft', {
      date: momentText(earlier),
    })
  }
  return t(isDamaged ? 'compare.damagedLeft' : 'compare.nothingLeft')
})
const isLost = computed(() => problem.state === 'missing' && problem.earlier === null && !problem.isDamaged)
const asksToForget = ref(false)
</script>

<template>
  <Sheet :title="storeTitle(problem, vault ?? '')" :context="inside ? undefined : vault === null || ['noDatabase', 'newerDatabase', 'busy', 'diskFull'].includes(problem.state) ? t('backup.onThisDevice') : vault">
    <template v-if="'database' in problem">
      <p v-if="problem.state === 'copyNewer'">
        {{ t('compare.copyNewer') }}
      </p>
      <p v-else-if="problem.state === 'copyDifferent'">
        {{ t('compare.copyDifferent') }}
      </p>
      <p v-else>
        {{ t('compare.olderThanMark', { left: problem.copy === null ? 'one' : 'two' }) }}
      </p>
      <p v-if="problem.copy !== null && problem.copy === problem.database">
        {{ t('compare.sameDate') }}
      </p>
      <p v-if="problem.copy !== null">
        {{ t('compare.chooseOne') }}
      </p>
      <ul class="border-t">
        <li v-for="{ which, name, at, note, button, isMain } in states" :key="which" class="flex flex-wrap items-center gap-3 border-b py-3">
          <div class="min-w-35 flex-1">
            <b class="font-650">{{ name }}</b>
            <p class="text-small text-muted-foreground">
              {{ t('compare.savedAt', { date: momentText(at) }) }}
            </p>
            <p v-if="note" class="text-small font-semibold">
              {{ note }}
            </p>
          </div>
          <Button :kind="isMain ? 'main' : 'quiet'" :disabled="working" @click="$emit('take', which)">
            {{ button }}
          </Button>
        </li>
      </ul>
    </template>

    <template v-else-if="problem.state === 'missing'">
      <p>
        {{ t('compare.notInDatabase') }}
        <template v-if="problem.copy">
          {{ t('compare.copyHasIt', { date: momentText(problem.copy.savedAt), last: problem.copy.isLast ? 'yes' : 'no' }) }}
        </template>
        <template v-else>
          {{ rest }}
        </template>
      </p>
      <p v-if="problem.isDamaged && !problem.copy">
        {{ t('compare.restartHelps') }}
      </p>
      <p v-if="problem.exported">
        {{ problem.exported.kitId ? t('compare.lastBackup', { date: dateText(problem.exported.at), kit: problem.exported.kitId }) : t('compare.lastBackupNoKit', { date: dateText(problem.exported.at) }) }}
      </p>
      <p v-else>
        {{ t('compare.noKnownBackup') }}
      </p>
    </template>

    <template v-else-if="problem.state === 'noDatabase'">
      <p>
        {{ problem.canReplace ? t('compare.stillNoDatabase') : t('compare.noDatabase') }}
      </p>
      <template v-if="problem.canReplace">
        <p>{{ t('compare.replaceAbout') }}</p>
        <Notice v-if="problem.notShown.length || problem.lacksLast.length || problem.oldAccess.length" warning :title="t('compare.alsoLost')">
          <p v-if="problem.notShown.length">
            {{ t('compare.lostVaults', { vaults: listText(problem.notShown) }) }}
          </p>
          <p v-if="problem.lacksLast.length">
            {{ t('compare.lostChanges', { vaults: listText(problem.lacksLast) }) }}
          </p>
          <p v-if="problem.oldAccess.length">
            {{ t('compare.lostAccess', { vaults: listText(problem.oldAccess) }) }}
          </p>
        </Notice>
      </template>
      <template v-else>
        <p v-if="problem.notShown.length">
          {{ t('compare.notShown', { vaults: listText(problem.notShown) }) }}
        </p>
        <p v-if="problem.lacksLast.length">
          {{ t('compare.showsOlder', { vaults: listText(problem.lacksLast) }) }}
        </p>
      </template>
    </template>
    <p v-else-if="problem.state === 'newerDatabase'">
      {{ t('compare.newerDatabase') }}
    </p>
    <p v-else-if="problem.state === 'busy'">
      {{ t('compare.busy') }}
    </p>

    <template v-else-if="problem.state === 'diskFull'">
      <p v-if="problem.canRead">
        {{ t('compare.canRead') }}
        <template v-if="problem.lacksLast">
          {{ t('compare.lacksLast') }}
        </template>
      </p>
      <p v-else>
        {{ vault === null ? t('compare.cantShowAny') : t('compare.cantShow', { vault }) }}
      </p>
      <p>{{ t('compare.freeSpace') }}</p>
    </template>

    <Problem :title="t('compare.notDone')" :text="failure" />
    <template v-if="!('database' in problem)" #actions>
      <template v-if="problem.state === 'missing'">
        <Button v-if="problem.copy" :loading="working" @click="$emit('take', 'copy')">
          {{ t('compare.useCopy') }}
        </Button>
        <Button v-else-if="problem.earlier !== null" :loading="working" @click="$emit('earlier')">
          {{ t('compare.openEarlier') }}
        </Button>
        <Button :kind="problem.copy || problem.earlier !== null ? 'quiet' : 'main'" :disabled="working" @click="$emit('restore')">
          {{ t('start.restore') }}
        </Button>
        <Button v-if="!problem.copy" kind="link" :disabled="working" @click="asksToForget = true">
          {{ t('compare.forget') }}
        </Button>
      </template>
      <template v-else-if="problem.state === 'noDatabase'">
        <Button v-if="problem.canRead" :disabled="working" @click="$emit('read')">
          {{ t('compare.showCodes') }}
        </Button>
        <Button v-if="problem.canReplace" :kind="problem.canRead ? 'quiet' : 'main'" :loading="working" @click="$emit('replace')">
          {{ t('compare.replace') }}
        </Button>
      </template>
      <template v-else>
        <Button v-if="problem.state === 'diskFull' && problem.canRead" :disabled="working" @click="$emit('read')">
          {{ t('compare.showCodes') }}
        </Button>
        <Button :kind="problem.state === 'diskFull' && problem.canRead ? 'quiet' : 'main'" :loading="working" @click="$emit('retry')">
          {{ t('common.tryAgain') }}
        </Button>
      </template>
    </template>
    <AlertDialog
      v-model:open="asksToForget"
      :title="t('compare.forgetTitle', { vault: vault ?? '' })"
      :description="isLost ? t('compare.forgetLost') : t('compare.forgetLeft')"
      :cancel="t('compare.keepShowing')"
    >
      <template #actions>
        <AlertAction kind="danger" @click="$emit('forget')">
          {{ t('compare.forgetIt') }}
        </AlertAction>
      </template>
    </AlertDialog>
  </Sheet>
</template>
