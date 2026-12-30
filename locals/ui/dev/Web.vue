<script setup lang="ts">
import type { VaultView } from '../src/index'
import { ref } from 'vue'
import { CanDelete, EntryList, PageParts, UpdateReady, useNarrow, VaultFrame, Welcome } from '../src/index'
import * as data from './page-data'
import { chosen } from './theme'
import { webStates } from './web-data'

// What only the web app says, in `?state=`. A backup that a browser only downloads is in `setup.html`.

const state = new URLSearchParams(location.search).get('state') ?? 'canDelete'
const { installation, notice } = webStates[state]!
const update = ref(notice?.update)
/** The last thing that the app would do */
const done = ref('')

const vaults: VaultView[] = [
  {
    ...data.vaults[0]!,
    backup: { state: 'none', kitSaved: notice?.missing !== 'kit' },
  },
]
const entries = data.entries().filter(({ vault }) => vault === 1).map(({ view }) => view)
const query = ref('')
const isNarrow = useNarrow()
</script>

<template>
  <PageParts>
    <Welcome v-if="!notice" v-model:look="chosen.look" :mode="chosen.mode" :installation="installation" @create="done = 'create'" @restore="done = 'restore'" @join="done = 'join'" @install="done = 'install'" @home="done = 'home'" />
    <VaultFrame v-else :vaults="vaults" :current="1" shows="code" :counts="{ code: 11, password: 3, token: 2, trash: 0 }" :says-backup="!!notice.missing">
      <template #notice>
        <UpdateReady v-if="update" :working="update === 'working'" :refused="update === 'refused'" @update="update = 'refused'" />
        <CanDelete v-if="notice.missing" class="mx-3.5 my-2.5" :missing="notice.missing" :installation="installation" :can-sync="notice.missing === 'copy'" @sync="done = 'sync'" @export="done = 'export'" @kit="done = 'kit'" />
      </template>
      <template #list="{ notices }">
        <EntryList v-model:query="query" :entries="entries" kind="code" :opened="isNarrow ? undefined : null" :has-pages="isNarrow">
          <template #top>
            <component :is="notices" v-if="notices" />
          </template>
        </EntryList>
      </template>
      <p class="p-5 text-muted-foreground">
        Choose an entry to see it here.
      </p>
    </VaultFrame>
    <output class="sr-only">{{ done }}</output>
  </PageParts>
</template>
