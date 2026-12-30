// Names what the user reads that is still in the code and not in the sheets of `locals/locales`:
// `node locals/locales/scripts/find-texts.mjs [folders or files]`. It guesses, in scripts by capital letters and spaces.
import { globSync, readFileSync, statSync } from 'node:fs'
import path from 'node:path'
import process from 'node:process'
import { parse } from 'vue/compiler-sfc'

const ATTRIBUTES = /^(?:label|title|hint|placeholder|context|submit|action|cancel|description|problem|text|name|alt|aria-(?:label|description|valuetext|roledescription))$/
const WORDS = /[A-Z][a-z][^/\\]*|[a-z]+ [a-z]+/

const root = path.resolve(import.meta.dirname, '../../..')
const wanted = process.argv.slice(2)
const files = (wanted.length
  ? wanted
  : ['locals/ui/src', 'locals/app/src', 'apps/extension/src']).flatMap(name => statSync(name).isFile()
  ? [name]
  : globSync(`${name}/**/*.{ts,vue}`)).filter(name => !/\.test\.ts$/.test(name))

let number = 0
function say(file, line, text) {
  number++
  console.log(`${path.relative(root, path.resolve(file))}:${line}  ${text.trim().replace(/\s+/g, ' ').slice(0, 120)}`)
}

/** Texts in quotation marks that begin like a sentence, without comments, classes and errors for developers. */
function inScript(file, code, start) {
  for (const [index, line] of code.split('\n').entries()) {
    if (/^\s*(?:\/\/|\*|\/\*|import\b)|new (?:Range|Type|Syntax)?Error\(/.test(line))
      continue
    for (const [, , text] of line.matchAll(/(['`])((?:(?!\1)[^\\\n])*)\1/g)) {
      if (/^[A-Z“][a-z’]+(?: |$|\.)/.test(text) || (/ /.test(text) && /^[a-z]+(?: [\w’“”$.{},()-]+){2,}/.test(text) && !/[[\]:]|(?:^| )(?:flex|grid|text-|border|min-|max-|size-)/.test(text)))
        say(file, start + index, text)
    }
  }
}

function inTemplate(file, node) {
  if (node.type === 2 && /[a-z]{2}/i.test(node.content))
    say(file, node.loc.start.line, node.content)
  if (node.type === 5)
    inScript(file, node.content.content, node.loc.start.line)
  for (const prop of node.props ?? []) {
    if (prop.type === 6 && ATTRIBUTES.test(prop.name) && prop.value && WORDS.test(prop.value.content))
      say(file, prop.loc.start.line, `${prop.name}="${prop.value.content}"`)
    if (prop.type === 7 && prop.exp && prop.arg?.content !== 'class')
      inScript(file, prop.exp.loc.source, prop.exp.loc.start.line)
  }
  node.children?.forEach(child => inTemplate(file, child))
}

for (const file of files) {
  const source = readFileSync(file, 'utf8')
  if (file.endsWith('.ts')) {
    inScript(file, source, 1)
    continue
  }
  const { template, scriptSetup } = parse(source).descriptor
  if (scriptSetup)
    inScript(file, scriptSetup.content, scriptSetup.loc.start.line)
  if (template)
    inTemplate(file, template.ast)
}
console.log(`${number} left`)
process.exitCode = number ? 1 : 0
