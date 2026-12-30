<script setup lang="ts">
import type { KitKind } from '@y3p/core'
import type { KeysChanged, KitView } from '../model'
import { t } from '@local/locales'
import { computed, ref } from 'vue'
import KitKinds from '../kit/KitKinds.vue'
import Problem from '../lib/Problem.vue'
import Sheet from '../lib/Sheet.vue'
import { Button, RadioCard, RadioCards } from '../parts'
import KeysDone from './KeysDone.vue'

/**
 * For a vault that has a kit. `make` replaces it at once, and then `ShowKit` and `CheckKit` follow, or
 * `SkipKit` with `oldKit`. In both cases, this page says at the end with `result` what happened.
 */
const { vault, kit } = defineProps<{
  vault: string
  /** The old one, also at the end */
  kit: KitView
  working?: boolean
  /** Why the last try failed, also one to change the copy that is left. Nothing before each new one. */
  problem?: string
  result?: KeysChanged | null
  /** At the end: `CheckKit` confirmed the new kit. Without it, the page says that the kit was not saved. */
  isSaved?: boolean
}>()
const emit = defineEmits<{
  make: [kind: KitKind]
  newVault: []
  export: []
  again: []
  done: []
  cancel: []
}>()

const step = ref<'why' | 'advice'>('why')
const why = ref<'other' | 'known'>()
const kind = ref<KitKind>(kit.kind)
// All strict kits of a vault hold the same secret key, so a new kit never makes one useless.
/** The old one opens a copy without a password, and the user wants that no kit does. */
const isStricter = computed(() => kit.kind === 'normal' && kind.value === 'strict')

const named = computed(() => ({ id: kit.id, vault }))

function go() {
  if (why.value === 'known' || isStricter.value)
    step.value = 'advice'
  else
    emit('make', kind.value)
}
</script>

<template>
  <KeysDone
    v-if="result"
    :title="isSaved ? t('keys.kitSaved') : t('keys.kitReplaced', { id: kit.id })"
    :vault="vault"
    what="kit"
    :result="result"
    :working="working"
    :problem="problem"
    :no-export="!isSaved"
    @export="$emit('export')"
    @again="$emit('again')"
    @done="$emit('done')"
  >
    <p v-if="isSaved">
      {{ t(kit.kind === 'strict' ? 'keys.savedStrict' : 'keys.savedNormal', named) }}
    </p>
    <template v-else-if="kit.kind === 'strict'">
      <p>{{ t('keys.unsavedStrict', named) }}</p>
      <p>{{ t('keys.unsavedStrictNext') }}</p>
    </template>
    <template v-else>
      <p>{{ t('keys.unsavedNormal', named) }}</p>
      <p>{{ t('keys.unsavedNormalNext') }}</p>
    </template>
  </KeysDone>

  <Sheet v-else-if="step === 'why'" :title="t('keys.newKit')" :context="`${vault} · ${t('kit.named', { id: kit.id })}`">
    <p>
      {{ t(kit.kind === 'strict' ? 'keys.newKitStrict' : 'keys.newKitNormal', named) }}
    </p>
    <h2 class="font-650">
      {{ t('keys.whyKit') }}
    </h2>
    <RadioCards v-model="why" :label="t('keys.reason')" class="grid gap-3.5">
      <RadioCard plain value="other" :label="t('keys.another')" :hint="t('keys.anotherKitHint')" />
      <RadioCard plain value="known" :label="t('keys.kitKnown')" :hint="t('keys.kitKnownHint')" />
    </RadioCards>
    <h2 class="font-650">
      {{ t('keys.kindOfNew') }}
    </h2>
    <KitKinds v-model="kind" />
    <Problem :title="t('keys.kitNotMade')" :text="problem" />
    <template #actions>
      <Button :disabled="!why" :loading="working" @click="go">
        {{ t('common.continue') }}
      </Button>
      <Button kind="quiet" :disabled="working" data-back @click="$emit('cancel')">
        {{ t('common.cancel') }}
      </Button>
    </template>
  </Sheet>

  <!-- Without `known`, only somebody with a normal kit comes here. -->
  <Sheet v-else :title="t('keys.kitNotEnough')" :context="`${vault} · ${t('kit.named', { id: kit.id })}`">
    <p>
      {{ t(why !== 'known' ? 'keys.kitFound' : kit.kind === 'normal' ? 'keys.kitKnownNormal' : 'keys.kitKnownStrict', named) }}
    </p>
    <p>{{ t(why === 'known' ? 'keys.adviceKnown' : 'keys.advice') }}</p>
    <Problem :title="t('keys.kitNotMade')" :text="problem" />
    <template #actions>
      <Button :disabled="working" @click="$emit('newVault')">
        {{ t('keys.copyAll') }}
      </Button>
      <Button kind="quiet" :loading="working" @click="$emit('make', kind)">
        {{ t('keys.onlyKit') }}
      </Button>
      <Button kind="link" :disabled="working" @click="step = 'why'">
        {{ t('common.back') }}
      </Button>
    </template>
  </Sheet>
</template>
