# @local/locales

All words of y3p, in sheets of `src/sheets` with one column for each language, and `t()`, which gives them. [spreadsheet-i18n](https://github.com/NamesMT/spreadsheet-i18n--mono) reads the sheets.

```ts
import { t } from '@local/locales'

t('trash.title')
t('trash.reminder', { number: 3 })
```

`pnpm -F @local/locales build` makes `dist` after each change of a sheet, with the types of all keys and their values; `dev` does it by itself. `dist` is never edited.

## Writing a text

- **A key** is the name of its sheet, a dot, and a name in camel case that says what it is for: `trash.reminder`.
- **A whole sentence is one text.** Never put sentences together from parts, or put a word like “code” into one: other languages have another order, genders and cases. Use a choice, or a text for each case.
- **Description** tells translators what they cannot see: that it is a button, where it stands, what a value is.
- **Values:** `{name}`. A number is written as the language does it.
- **`{browser}`** is the name of the browser: Chrome or Firefox in the extension, and that of the user in the web app. `t()` fills it in by itself. Where a browser needs other words, it is a choice too: `{browser, select, Firefox {…} other {…}}`.
- **Plurals:** `{number, plural, one {# entry} other {# entries}}`. `#` is the number. `=0 {…}` is for exactly 0.
- **Choices:** `{kind, select, password {Password copied.} other {Code copied.}}`. `other` is always there.
- **Parts that look different:** `Press <b>Export</b>, or <link>read more</link>`, drawn with `<T k="…" :v="{ … }">` of `locals/ui/src/lib`. `<b>` is bold, and any other tag is a slot.
- `{`, `}`, `<` and `>` can't stand for themselves.
- Dates, times and lists come from `locals/ui/src/lib/texts.ts`.
- `t()` runs when something is drawn, never at the top level of a module: there is no language yet, and the user can change it. In `<script setup>`, use `computed` or call it in the template.
- Workers have no texts. They give codes, and the page has the words.

## Translating

- When the English changes, change the other languages too, or empty their cells. An empty cell shows English.
- Keep all values, tags and choices. Give a plural every form that the language has: Russian needs `one`, `few`, `many` and `other`, and Japanese only `other`.
- Keep `{browser}`, and the names y3p, Chrome, Google Drive, OneDrive and the like, and what stands on the screens of other apps, as these write it in that language.
- Speak to the user as the [glossary](./GLOSSARY.md) says, always the same, and use its words.
- The texts about losing the master password or the recovery kit, about erasing, and about files without encryption must say exactly what the English says. Somebody who speaks the language well checks them.

The tests find missing values, tags and plural forms, and keys that nothing uses.

## Another language

Add it to `src/languages.ts` and `src/index.ts`, a column to every sheet, and a file to `apps/extension/store` for the Chrome Web Store. Add a row to [LANGUAGES.md](./LANGUAGES.md), which says who made and who checked each language: somebody who speaks it fluently has to [review a new one](../../CONTRIBUTING.md#add-a-language).
