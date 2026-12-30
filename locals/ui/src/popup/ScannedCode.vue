<script setup lang="ts">
import type { FormValues, VaultView } from '../model'
import { t } from '@local/locales'
import { computed, nextTick, onMounted, ref, useId, watch } from 'vue'
import { address } from '../entry/texts'
import { speak } from '../lib/speak'
import T from '../lib/T.vue'
import { vaultName } from '../lock/texts'
import { Button, Checkbox, Field, Input, Notice, Select } from '../parts'
import PopupBox from './PopupBox.vue'

/**
 * Saves a scanned code. The code itself is neither here nor on the screen before it is saved: nobody should
 * use one on a website and then lose it with the popup.
 */
const { vaults, website = null, saving = false, failed = false } = defineProps<{
  /** Those that are open and can be changed */
  vaults: readonly VaultView[]
  /** The address of the page with the QR code */
  website?: string | null
  saving?: boolean
  /** The last try to save it failed. */
  failed?: boolean
}>()
const emit = defineEmits<{ save: [], cancel: [] }>()
const vault = defineModel<number>('vault', { required: true })
const values = defineModel<Pick<FormValues, 'name' | 'account' | 'websites'>>('values', { required: true })

const id = useId()
/** Only after a try to save, not while the name is typed. */
const asksName = ref(false)
const error = computed(() => asksName.value && !values.value.name.trim()
  ? t('popup.typeName')
  : undefined)

const inVault = computed({
  get: () => String(vault.value),
  set: (number) => {
    vault.value = Number(number)
  },
})
const canFill = computed({
  get: () => values.value.websites.some(({ address }) => address === website),
  set: (on) => {
    const others = values.value.websites.filter(({ address }) => address !== website)
    change({
      websites: on
        ? [
            ...others,
            { address: website!, subdomains: false },
          ]
        : others,
    })
  },
})
/** As a new object, so that the app hears of each change and keeps it. */
function change(changes: Partial<typeof values.value>) {
  values.value = {
    ...values.value,
    ...changes,
  }
}

watch(() => failed, (failed) => {
  if (failed)
    speak(t('popup.notSavedSpoken'))
})

const focusName = () => document.getElementById(id)?.focus()
onMounted(focusName)

async function save() {
  if (saving)
    return
  asksName.value = true
  if (!error.value)
    return emit('save')
  await nextTick()
  focusName()
}
</script>

<template>
  <PopupBox>
    <form class="min-h-0 flex flex-1 flex-col" @submit.prevent="save">
      <div class="min-h-0 flex flex-1 flex-col gap-3.5 overflow-y-auto p-edge">
        <div>
          <h1 class="text-title font-650 leading-tight wrap-anywhere">
            <T v-if="vaults.length === 1" k="popup.addCodeTo" :v="{ vault: vaultName(vaults[0]!) }">
              <template #vault="{ text }">
                <bdi>{{ text }}</bdi>
              </template>
            </T>
            <template v-else>
              {{ t('popup.addCode') }}
            </template>
          </h1>
          <p class="mt-1.5 text-muted-foreground">
            {{ t('popup.notSavedYet') }}
          </p>
        </div>
        <Notice v-if="failed && !saving" warning :title="t('popup.notSavedTitle')">
          {{ t('popup.notSavedText') }}
        </Notice>
        <Field v-if="vaults.length > 1" :label="t('popup.vault')">
          <Select v-model="inVault" :options="vaults.map(vault => ({ value: String(vault.number), label: vaultName(vault) }))" />
        </Field>
        <Field :id="id" :label="t('field.name')" required :error="error">
          <Input :model-value="values.name" @update:model-value="change({ name: $event })" />
        </Field>
        <Field :label="t('field.account')">
          <Input :model-value="values.account" @update:model-value="change({ account: $event })" />
        </Field>
        <Checkbox v-if="website" v-model="canFill" :label="t('popup.allowFillingOn', { website: address(website) })" />
      </div>
      <div class="flex flex-wrap gap-2.5 border-t px-edge py-2.5">
        <Button type="submit" :loading="saving">
          {{ saving ? t('common.saving') : failed ? t('common.tryAgain') : t('common.save') }}
        </Button>
        <Button kind="quiet" data-back @click="$emit('cancel')">
          {{ t('common.cancel') }}
        </Button>
      </div>
    </form>
  </PopupBox>
</template>
