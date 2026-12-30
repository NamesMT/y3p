<script setup lang="ts">
import type { FreshKeysProps } from './fresh'
import { t } from '@local/locales'
import { computed } from 'vue'
import Problem from '../lib/Problem.vue'
import Sheet from '../lib/Sheet.vue'
import { sentences } from '../lib/texts'
import { Button, Notice } from '../parts'
import { cloudOf } from '../sync/clouds'
import CopyLeft from './CopyLeft.vue'
import FreshStep from './FreshStep.vue'

const { vault, old, backup, sync, isElsewhere, changed, left, trash, refused, hasUnknown } = defineProps<FreshKeysProps>()
defineEmits<{
  kit: []
  export: []
  connect: []
  addDevice: []
  websites: []
  lockOut: []
  endOld: []
  unlockOld: []
  remove: []
  hide: []
  close: []
}>()

const cloud = computed(() => old?.storage && cloudOf(old.storage))
const needsCare = computed(() => refused || hasUnknown || left?.drafts || left?.entries.length || left?.others)
const complete = computed(() => !old && !refused && !hasUnknown && backup === 'fine'
  && (sync === 'off' || (sync === 'synced' && isElsewhere)) && changed.done === changed.all)
const beforeStopping = computed(() => {
  if (backup !== 'fine') {
    return t(sync === 'synced'
      ? 'fresh.needBackup'
      : 'fresh.needBoth', { vault })
  }
  return sync === 'synced'
    ? ''
    : t('fresh.needSync', { vault })
})
</script>

<template>
  <Sheet :title="t('keys.leftToDo')" :context="vault">
    <Notice warning :title="t('fresh.copies')">
      {{ t('fresh.most') }}
    </Notice>
    <Problem :title="t('fresh.problem')" :text="problem" />
    <ol class="list-decimal pl-6 marker:font-650">
      <FreshStep v-if="old?.storage" :title="t('fresh.lockOut')">
        <p v-if="cloud">
          {{ t('fresh.cloud', { cloud: cloud.name, owner: cloud.owner }) }}
        </p>
        <template v-else>
          <p>{{ old.storage === 'server' ? t('fresh.server', { old: old.name }) : t('fresh.s3') }}</p>
          <Button v-if="!old.isOpen" kind="quiet" :disabled="working" @click="$emit('unlockOld')">
            {{ t('fresh.unlock', { old: old.name }) }}
          </Button>
          <Button v-else kind="quiet" :disabled="working" @click="$emit('lockOut')">
            {{ old.storage === 'server' ? t('fresh.devices', { old: old.name }) : t('fresh.key') }}
          </Button>
        </template>
      </FreshStep>
      <FreshStep :title="t('fresh.backup')">
        <p v-if="backup === 'fine'">
          {{ t('fresh.saved') }}
        </p>
        <template v-else-if="backup === 'noKit'">
          <p>{{ t('fresh.kit', { vault }) }}</p>
          <Button :disabled="working" @click="$emit('kit')">
            {{ t('common.saveKit') }}
          </Button>
        </template>
        <template v-else>
          <p>{{ backup === 'behind' ? t('fresh.behind') : t('fresh.file') }}</p>
          <Button :disabled="working" @click="$emit('export')">
            {{ backup === 'behind' ? t('common.exportNew') : t('common.exportBackup') }}
          </Button>
        </template>
      </FreshStep>
      <FreshStep v-if="old?.storage || sync !== 'off'" :title="t('fresh.sync', { vault })">
        <template v-if="sync === 'off'">
          <p>{{ t('fresh.off') }}</p>
          <Button kind="quiet" :disabled="working" @click="$emit('connect')">
            {{ t('sync.setUp') }}
          </Button>
        </template>
        <p v-else>
          {{ sync === 'waiting' ? t('sync.waiting') : t('sync.synced') }}
        </p>
      </FreshStep>
      <FreshStep v-if="sync === 'synced'" :title="t('syncSetup.bringOthers')" :state="isElsewhere ? t('fresh.elsewhere') : t('fresh.here')">
        <p>{{ t('fresh.join') }}</p>
        <Button kind="quiet" :disabled="working" @click="$emit('addDevice')">
          {{ t('sync.add') }}
        </Button>
      </FreshStep>
      <FreshStep :title="t('fresh.websites')" :state="t('fresh.count', changed)">
        <p>{{ t('fresh.change') }}</p>
        <Button :kind="changed.done === changed.all ? 'quiet' : 'main'" :disabled="working" @click="$emit('websites')">
          {{ t('fresh.list') }}
        </Button>
      </FreshStep>
      <FreshStep v-if="old?.storage" :title="t('fresh.end', { old: old.name })" :state="old.isOpen ? t('fresh.stillOn') : t('common.lockedVault', { vault: old.name })">
        <p>{{ t('fresh.offline') }}</p>
        <p v-if="beforeStopping" class="font-560">
          {{ beforeStopping }}
        </p>
        <Button v-else-if="!old.isOpen" kind="quiet" :disabled="working" @click="$emit('unlockOld')">
          {{ t('fresh.unlock', { old: old.name }) }}
        </Button>
        <Button v-else kind="quiet" :disabled="working" @click="$emit('endOld')">
          {{ t('syncSetup.stopAndDelete') }}
        </Button>
      </FreshStep>
      <FreshStep v-if="old" :title="t('fresh.remove', { old: old.name })">
        <Notice v-if="refused" warning :title="t('keys.refused', { number: refused })">
          {{ t('keys.refusedInVault', { number: refused, vault: old.name }) }}
        </Notice>
        <Notice v-if="hasUnknown" warning :title="t('keys.unknown')">
          {{ t('keys.unknownInVault', { vault: old.name }) }}
        </Notice>
        <CopyLeft v-if="old.isOpen" :old-vault="old.name" :name="vault" :drafts="left?.drafts ?? 0" :newer="left" />
        <p v-if="needsCare">
          {{ sentences(t('keys.keepUntil', { left: refused || left?.entries.length ? 'entries' : 'other', vault: old.name }), t('fresh.thenRemove')) }}
        </p>
        <p v-if="old.storage">
          {{ t('fresh.stopFirst') }}
        </p>
        <p v-else-if="old.isOpen && !left">
          {{ t('fresh.thenRemove') }}
        </p>
        <template v-else-if="!old.isOpen">
          <p>{{ t('fresh.unchecked', { old: old.name }) }}</p>
          <Button kind="quiet" :disabled="working" @click="$emit('unlockOld')">
            {{ t('fresh.unlock', { old: old.name }) }}
          </Button>
        </template>
        <p v-else-if="backup !== 'fine'">
          {{ t('fresh.needBackup', { vault }) }}
        </p>
        <template v-else-if="!needsCare">
          <p>{{ trash ? t('keys.notNeededButTrash', { number: trash, vault: old.name }) : t('fresh.putBack') }}</p>
          <Button kind="quiet" :disabled="working" @click="$emit('remove')">
            {{ t('common.removeVault', { vault: old.name }) }}
          </Button>
        </template>
      </FreshStep>
    </ol>
    <p class="text-small text-muted-foreground">
      {{ t('fresh.local') }}
    </p>
    <template #actions>
      <Button kind="quiet" data-back :disabled="working" @click="$emit('close')">
        {{ t('common.close') }}
      </Button>
      <Button :kind="complete ? 'main' : 'link'" :disabled="working" @click="$emit('hide')">
        {{ t('fresh.hide') }}
      </Button>
    </template>
  </Sheet>
</template>
