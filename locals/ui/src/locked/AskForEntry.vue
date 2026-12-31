<script setup lang="ts">
import type { PasskeyWebsite } from '../site-passkeys/website'
import { t } from '@local/locales'
import { computed, useTemplateRef, watch } from 'vue'
import { address } from '../entry/texts'
import { isolated } from '../lib/texts'
import { Dialog } from '../parts'
import RelatedDomain from '../site-passkeys/RelatedDomain.vue'
import { useSafeWindow } from '../site-passkeys/safe'
import SiteName from '../site-passkeys/SiteName.vue'
import OwnerForm from './OwnerForm.vue'

/**
 * Before a secret with the extra lock is used, each time. It is open as long as it is there: the app takes it away
 * after a right answer and after `cancel`.
 */
const { name = '', host, count, website } = defineProps<{
  /** Of the entry. Empty if it has none. */
  name?: string
  /** Only for filling: the address of the page */
  host?: string
  /** Confirming a website passkey request, in its own window. */
  website?: PasskeyWebsite
  account?: string
  /** In place of an entry: how many of the vault are needed for one action, such as an export */
  count?: number
  vaultName: string
  hasPasskey?: boolean
  /** The vault has a normal kit. A strict one opens nothing without the master password. */
  canUseKit?: boolean
  /** Of a backup, which nothing else opens. A strict kit needs the master password too. */
  onlyKit?: 'normal' | 'strict'
  isBusy?: boolean
  /** Why the last try failed. Nothing before each new one. */
  error?: string
}>()
defineEmits<{ password: [password: string], kit: [code: string, password?: string], passkey: [], cancel: [] }>()

if (website)
  useSafeWindow()
const heading = useTemplateRef('heading')
// After the dialog and OwnerForm have placed the focus.
watch(heading, element => element && setTimeout(() => element.focus()))
const title = computed(() => {
  if (website)
    return t('sitePasskeys.confirmYou')
  if (count !== undefined)
    return t('locked.askAll', { number: count })
  if (host === undefined) {
    return name
      ? t('locked.askEntry', {
          name: isolated(name),
        })
      : t('locked.askUnnamed')
  }
  const filling = isolated(address(host))
  return name
    ? t('locked.askFill', {
        name: isolated(name),
        website: filling,
      })
    : t('locked.askFillUnnamed', { website: filling })
})
const about = computed(() => website
  ? undefined
  : count === undefined
    ? t(host === undefined
        ? 'locked.askAbout'
        : 'locked.askFillAbout')
    : t('locked.askAllAbout'))
</script>

<template>
  <Dialog open :title="title" :description="about" @update:open="$emit('cancel')">
    <h3 v-if="website" ref="heading" tabindex="-1" class="focus-visible:(shadow-none outline-none)">
      <SiteName :website="website" />
      <RelatedDomain :website="website" />
      <span v-if="name || account" class="block wrap-anywhere text-small">
        <bdi v-if="name">{{ name }}</bdi><template v-if="name && account && account !== name"> · </template><bdi v-if="account !== name">{{ account }}</bdi>
      </span>
    </h3>
    <OwnerForm
      :vault-name="vaultName"
      :submit="t('common.continue')"
      :has-passkey="hasPasskey"
      :can-use-kit="canUseKit"
      :only-kit="onlyKit"
      :is-busy="isBusy"
      :error="error"
      @password="password => $emit('password', password)"
      @kit="(code, password) => $emit('kit', code, password)"
      @passkey="$emit('passkey')"
      @cancel="$emit('cancel')"
    />
  </Dialog>
</template>
