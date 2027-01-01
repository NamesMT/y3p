<script setup lang="ts">
import { useData, withBase } from 'vitepress'
import { computed, onMounted, onUnmounted, ref } from 'vue'
import EveryDay from './EveryDay.vue'

const { frontmatter, localeIndex } = useData()
/** The sheet `site.csv` of `locals/locales`: `config.ts` puts its texts into this page. */
const t = (key: string): string => frontmatter.value.texts[`site.${key}`]
/** A page in the same language */
function to(page: string): string {
  return withBase(localeIndex.value === 'root'
    ? `/${page}`
    : `/${localeIndex.value}/${page}`)
}

/** What stands before and after the link in the text about the extension */
const CHROME = 'Chrome 157'
const aroundChrome = computed(() => t('extensionAbout').split(CHROME))

// The second line of the heading changes, once. Without a script or with reduced motion there is only the last one, and
// a screen reader never hears another. The styles below ask the same question, so nothing flashes before this runs.
const MOVES = '(scripting: enabled) and (prefers-reduced-motion: no-preference)'
const LINE_MS = 2600
/** Before the last one, which is in the template */
const lines = computed(() => [
  'line1',
  'line2',
  'line3',
  'line4',
  'line5',
].map(t))
const longest = computed(() => [
  ...lines.value,
  t('lineLast'),
].reduce((one, other) => other.length > one.length
  ? other
  : one))
const isReady = ref(false)
const shown = ref(lines.value.length)
const timer = ref<ReturnType<typeof setTimeout>>()
const isLast = computed(() => shown.value === lines.value.length)
const action = computed(() => {
  if (timer.value) {
    return {
      label: t('pause'),
      icon: 'M5 3h2v10H5zM9 3h2v10H9z',
    }
  }
  return isLast.value
    ? {
        label: t('play'),
        icon: 'M8 3V.5L4 4l4 3.5V5a4 4 0 1 1-4 4H2a6 6 0 1 0 6-6z',
      }
    : {
        label: t('goOn'),
        icon: 'M5 3l8 5-8 5z',
      }
})
function pause() {
  clearTimeout(timer.value)
  timer.value = undefined
}
function wait() {
  timer.value = setTimeout(() => {
    shown.value++
    if (isLast.value)
      pause()
    else
      wait()
  }, LINE_MS)
}
function press() {
  if (timer.value)
    return pause()
  if (isLast.value)
    shown.value = 0
  wait()
}
onMounted(() => {
  if (!matchMedia(MOVES).matches)
    return
  isReady.value = true
  shown.value = 0
  wait()
})
onUnmounted(pause)

const places = ['server', 's3', 'clouds', 'nowhere']
const questions = ['stops', 'together', 'leave']
</script>

<template>
  <div class="landing">
    <section class="hero">
      <div>
        <h1>
          {{ t('heading') }}
          <span class="lines" :class="{ ready: isReady }" :data-longest="longest">
            <template v-if="isReady">
              <span v-for="(line, index) in lines" :key="line" aria-hidden="true" :class="{ on: index === shown }">{{ line }}</span>
            </template>
            <span class="last" :class="{ on: isLast }">{{ t('lineLast') }}</span>
          </span>
        </h1>
        <button class="player" :class="{ ready: isReady }" type="button" :aria-label="action.label" :title="action.label" @click="press">
          <svg viewBox="0 0 16 16" width="16" height="16" aria-hidden="true"><path :d="action.icon" /></svg>
        </button>
        <p class="lead">
          {{ t('lead') }}
        </p>
        <p class="actions">
          <a class="main" :href="to('guide/start')">{{ t('start') }}</a>
          <a href="https://web.y3p.app">{{ t('webApp') }}</a>
          <a :href="to('security')">{{ t('protects') }}</a>
        </p>
      </div>
      <div class="shot">
        <img class="light-only" :src="withBase('/popup-light.webp')" width="420" height="560" :alt="t('popupShot')">
        <img class="dark-only" :src="withBase('/popup-dark.webp')" width="420" height="560" :alt="t('popupShot')">
      </div>
    </section>

    <section :aria-label="t('nameMeaning')" class="name">
      <p lang="en">
        <b>y</b>ep, <span><b>a</b>nother <b>a</b>uthenticator, <b>c</b>ross-</span><b>p</b>latform
      </p>
    </section>

    <section class="get">
      <h2>{{ t('get') }}</h2>
      <ul class="places">
        <li>
          <h3>{{ t('extension') }}</h3>
          <p class="versions">
            {{ aroundChrome[0] }}<a href="https://github.com/NamesMT/y3p/blob/main/docs/chrome-versions.md" aria-describedby="older-chrome">{{ CHROME }}</a>{{ aroundChrome[1] }}
            <span id="older-chrome" role="tooltip">{{ t('olderChrome') }}</span>
          </p>
          <a :href="to('guide/start')">{{ t('extensionGet') }}</a>
        </li>
        <li>
          <h3>{{ t('web') }}</h3>
          <p>{{ t('webAbout') }}</p>
          <a :href="to('guide/web')">{{ t('webGet') }}</a>
        </li>
      </ul>
      <p class="more">
        <a :href="to('guide/import')">{{ t('bring') }}</a>
      </p>
    </section>

    <section>
      <EveryDay />
    </section>

    <section>
      <div class="split">
        <div>
          <h2>{{ t('storage') }}</h2>
          <p class="lead">
            {{ t('storageAbout') }}
          </p>
        </div>
        <div class="way">
          <p>
            <svg viewBox="0 0 24 24" aria-hidden="true"><path d="M4 5h16v11H4zM2 19h20" /></svg>
            <b>{{ t('computer') }}</b>{{ t('opens') }}
          </p>
          <i />
          <p class="shut">
            <svg viewBox="0 0 24 24" aria-hidden="true"><path d="M6 11h12v9H6zM8.500 11V8a3.500 3.500 0 0 1 7 0v3" /></svg>
            <b>{{ t('place') }}</b>{{ t('cannotRead') }}
          </p>
          <i />
          <p>
            <svg viewBox="0 0 24 24" aria-hidden="true"><path d="M7 3h10v18H7zM11 18h2" /></svg>
            <b>{{ t('phone') }}</b>{{ t('opens') }}
          </p>
        </div>
      </div>
      <ul class="four">
        <li v-for="place in places" :key="place">
          <h3>{{ t(place) }}</h3>
          <p>{{ t(`${place}About`) }}</p>
        </li>
      </ul>
    </section>

    <section class="split turned">
      <div>
        <h2>{{ t('onlyYou') }}</h2>
        <p class="lead">
          {{ t('onlyYouAbout') }}
        </p>
        <p class="lead">
          {{ t('wayBack') }}
        </p>
        <p class="actions">
          <a :href="to('guide/backup')">{{ t('backup') }}</a>
          <a :href="to('security')">{{ t('protects') }}</a>
          <a :href="to('guide/limits')">{{ t('limits') }}</a>
        </p>
      </div>
      <div class="way" aria-hidden="true">
        <p>
          <svg viewBox="0 0 24 24"><path d="M6 3h8l4 4v14H6zM14 3v4h4M9.500 13h5v4h-5zM10.500 13v-1a1.500 1.500 0 0 1 3 0v1" /></svg>
          <b>Personal.y3p</b>
        </p>
        <em>+</em>
        <p>
          <svg viewBox="0 0 24 24"><path d="M4 4h6v6H4zM14 4h6v6h-6zM4 14h6v6H4zM14 14h2v2h-2zM18 18h2v2h-2zM18 14h2M14 20h2" /></svg>
          <b>{{ frontmatter.texts['demo.kit'] }}</b>
        </p>
        <em>=</em>
        <p class="shut">
          <svg viewBox="0 0 24 24"><path d="M6 11h12v9H6zM8.500 11V8a3.500 3.500 0 0 1 6.800-1.200" /></svg>
          <b>{{ frontmatter.texts['demo.vault'] }}</b>
        </p>
      </div>
    </section>

    <section class="split">
      <div>
        <h2>{{ t('format') }}</h2>
        <p class="lead">
          {{ t('formatAbout') }}
        </p>
        <p class="actions">
          <a href="https://github.com/NamesMT/y3p/tree/main/spec">{{ t('specification') }}</a>
          <a href="https://github.com/NamesMT/y3p/tree/main/crates/y3p-core">{{ t('core') }}</a>
        </p>
      </div>
      <div>
        <h2>{{ t('questions') }}</h2>
        <details v-for="question in questions" :key="question" name="questions">
          <summary>{{ t(question) }}</summary>
          <p>{{ t(`${question}About`) }}</p>
        </details>
      </div>
    </section>

    <section>
      <div class="help">
        <h2>{{ t('help') }}</h2>
        <p class="lead">
          {{ t('helpAbout') }}
        </p>
        <p class="lead">
          {{ t('helpYou') }}
        </p>
        <p class="actions">
          <a class="main" href="https://github.com/NamesMT/y3p/blob/main/CONTRIBUTING.md#try-to-break-it">{{ t('helpStart') }}</a>
          <a href="https://github.com/NamesMT/y3p/issues/new/choose">{{ t('helpTell') }}</a>
          <a href="https://github.com/NamesMT/y3p/security/advisories/new">{{ t('helpReport') }}</a>
        </p>
      </div>
    </section>

    <footer>
      <p>{{ t('footer') }}</p>
      <p>
        <a :href="to('privacy')">{{ t('privacy') }}</a>
        <a :href="to('server')">{{ t('ownServer') }}</a>
        <a href="https://github.com/NamesMT/y3p">{{ t('source') }}</a>
      </p>
    </footer>
  </div>
</template>

<style scoped>
.landing {
  max-width: 1152px;
  margin: 0 auto;
  padding: 0 24px;
  color: var(--vp-c-text-1);
}
section { padding: 56px 0; }
h1 {
  font-size: clamp(2.25rem, 5.4vw, 3.75rem);
  line-height: 1.08;
  font-weight: 750;
  letter-spacing: -0.02em;
  text-wrap: balance;
}
.lines { display: grid; color: var(--vp-c-brand-1); }
.lines > *, .lines::before { grid-area: 1 / 1; }
.player { display: none; }
/* As `MOVES` above */
@media (scripting: enabled) and (prefers-reduced-motion: no-preference) {
  /* The room of the longest line */
  .lines::before { content: attr(data-longest); visibility: hidden; }
  .lines > * { opacity: 0; transform: translateY(0.3em); transition: opacity 0.35s, transform 0.35s; }
  .lines > .on { opacity: 1; transform: none; transition: opacity 0.45s 0.25s, transform 0.45s 0.25s; }
  @starting-style {
    .lines > .on { opacity: 0; transform: translateY(0.3em); }
  }
  /* If the script never comes, the last line does. */
  .lines:not(.ready) > .last { opacity: 0; transform: none; transition: none; animation: come 0.45s 4s forwards; }
  .player {
    display: grid;
    place-items: center;
    width: 32px;
    height: 32px;
    margin: 12px 0 0 -8px;
    border-radius: 10px;
    color: var(--vp-c-text-3);
    visibility: hidden;
  }
  .player.ready { visibility: visible; }
  .player:hover { background: var(--shade); color: var(--vp-c-text-1); }
  .player + .lead { margin-top: 8px; }
}
@keyframes come { to { opacity: 1; } }
.player svg { fill: currentColor; }
h2 { font-size: 1.875rem; line-height: 1.2; font-weight: 700; letter-spacing: -0.01em; }
h3 { font-size: 1.125rem; font-weight: 650; }
.lead { margin-top: 16px; max-width: 38em; font-size: 1.125rem; line-height: 1.6; color: var(--vp-c-text-2); }
.actions { display: flex; flex-wrap: wrap; gap: 12px; margin-top: 28px; }
.actions a {
  padding: 10px 20px;
  border: 1px solid var(--vp-c-text-3);
  border-radius: 14px;
  font-weight: 650;
}
.actions a:hover { background: var(--shade); }
.actions .main { border-color: var(--rust); background: var(--rust); color: var(--vp-button-brand-text); }
.actions .main:hover { filter: brightness(0.94); }
.landing :is(a, button):focus-visible { outline: 3px solid var(--vp-c-text-1); outline-offset: 3px; }

.hero { display: grid; gap: 48px; align-items: center; padding-top: 64px; }
.shot { justify-self: center; padding: 24px; border-radius: 28px; background: var(--shade); }
.shot img { display: block; max-width: 100%; height: auto; border-radius: 14px; border: 1px solid var(--line); }
.hero .shot img { width: min(340px, 100%); margin: 0 auto; }
:global(.dark .landing .light-only), :global(html:not(.dark) .landing .dark-only) { display: none !important; }

.name { padding: 22px 0 34px; border-block: 1px solid var(--line); text-align: center; }
.name p { font-size: clamp(0.75rem, 4.2vw, 1.625rem); white-space: nowrap; line-height: 1.4; color: var(--vp-c-text-2); }
.name b { font-weight: 800; color: var(--vp-c-brand-1); }
/* The 3 of the name */
.name span { position: relative; display: inline-block; }
.name span::after {
  content: '3' / '';
  position: absolute;
  inset: 100% 0 auto;
  border-top: 2px solid var(--vp-c-brand-1);
  font-size: 0.8em;
  font-weight: 800;
  color: var(--vp-c-brand-1);
}

.places { display: grid; margin-top: 28px; border-top: 1px solid var(--line); }
.places li { display: grid; gap: 4px 24px; align-items: baseline; padding: 18px 0; border-bottom: 1px solid var(--line); }
.places p, .more { color: var(--vp-c-text-2); line-height: 1.5; }

.get { padding-bottom: 24px; }
.more { margin-top: 20px; }
.places a, .more a { color: var(--vp-c-brand-1); font-weight: 650; text-decoration: underline; text-underline-offset: 3px; }

.versions { position: relative; }
.places .versions a { color: inherit; font-weight: inherit; text-decoration-style: dotted; }
.versions span { position: absolute; z-index: 1; left: 0; bottom: calc(100% + 6px); max-width: min(26rem, 100%); padding: 10px 14px; border: 1px solid var(--line); border-radius: 10px; background: var(--vp-c-bg-elv); box-shadow: var(--vp-shadow-2); font-size: 0.875rem; color: var(--vp-c-text-1); visibility: hidden; }
.versions a:is(:hover, :focus-visible) ~ span { visibility: visible; }

.split > * { min-width: 0; }
.split { display: grid; gap: 40px 64px; }
.four { display: grid; gap: 28px 32px; margin-top: 40px; }
.four li { padding-top: 14px; border-top: 1px solid var(--line); }
.four p { margin-top: 6px; line-height: 1.5; color: var(--vp-c-text-2); }

.way { display: flex; align-items: start; min-width: 0; padding: 32px clamp(8px, 3vw, 20px); border-radius: 28px; background: var(--shade); font-size: 0.875rem; line-height: 1.35; color: var(--vp-c-text-2); }
.way p { flex: 1 1 0; min-width: 0; hyphens: auto; overflow-wrap: break-word; display: grid; justify-items: center; text-align: center; }
.way b { max-width: 100%; margin-top: 10px; font-size: clamp(0.8125rem, 3.4vw, 0.9375rem); color: var(--vp-c-text-1); }
.way svg { width: 40px; height: 40px; fill: none; stroke: var(--vp-c-text-1); stroke-width: 1.5; stroke-linejoin: round; stroke-linecap: round; }
.way .shut svg { stroke: var(--vp-c-brand-1); }
.way em { margin-top: 10px; font-style: normal; font-size: 1.5rem; }
.way i { flex: 0 1 clamp(14px, 5vw, 48px); border-top: 2px dashed var(--vp-c-brand-1); margin-top: 20px; }

.help { padding: clamp(28px, 5vw, 56px); border-radius: 28px; background: var(--shade); }
.help .lead { max-width: 46em; }

details { border-bottom: 1px solid var(--line); }
h2 + details { margin-top: 16px; }
summary { padding: 14px 0; font-weight: 650; cursor: pointer; }
summary:focus-visible { outline: 3px solid var(--vp-c-text-1); outline-offset: 3px; }
details p { padding-bottom: 16px; line-height: 1.6; color: var(--vp-c-text-2); }

footer {
  display: flex;
  flex-wrap: wrap;
  justify-content: space-between;
  gap: 12px 32px;
  padding: 28px 0 48px;
  border-top: 1px solid var(--line);
  font-size: 0.9375rem;
  color: var(--vp-c-text-2);
}
footer a { display: inline-block; margin-right: 20px; text-decoration: underline; text-underline-offset: 3px; }

@media (min-width: 720px) {
  .places li { grid-template-columns: 15em 1fr auto; }
  .four { grid-template-columns: 1fr 1fr; }
}
@media (min-width: 960px) {
  .split { grid-template-columns: 1fr 1fr; align-items: center; }
  section.split:not(.turned) { align-items: start; }
  .four { grid-template-columns: repeat(4, 1fr); }
  .hero { grid-template-columns: 1.25fr 1fr; padding-top: 80px; }
}
</style>
