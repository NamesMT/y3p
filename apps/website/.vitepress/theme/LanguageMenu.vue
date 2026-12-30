<script setup lang="ts">
import { useData } from 'vitepress'
import VPFlyout from 'vitepress/dist/client/theme-default/components/VPFlyout.vue'
import VPMenuLink from 'vitepress/dist/client/theme-default/components/VPMenuLink.vue'
import { useLangs } from 'vitepress/dist/client/theme-default/composables/langs'

/** In place of `VPNavBarTranslations` of VitePress, which has only the icon: see `config.ts`. */
const { theme } = useData()
const { localeLinks, currentLang } = useLangs({ correspondingLink: true })
</script>

<template>
  <VPFlyout class="languages" icon="vpi-languages" :button="currentLang.label" :label="`${theme.langMenuLabel}: ${currentLang.label}`">
    <VPMenuLink v-for="locale in localeLinks" :key="locale.link" :item="locale" />
  </VPFlyout>
</template>

<style scoped>
/* Below that, VitePress has the languages in another menu, with the name of the current one. */
.languages { display: none; }
.languages :deep(.option-icon) { margin-right: 6px; }

@media (min-width: 1280px) {
  .languages { display: flex; align-items: center; }
}
</style>
