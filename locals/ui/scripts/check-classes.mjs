import fs from 'node:fs'
import { createRequire } from 'node:module'
import path from 'node:path'
import { expandVariantGroup } from '@unocss/core'
import { babelParse, parse, walk } from 'vue/compiler-sfc'

/** Attributes, properties and props that hold class names, such as `enter-from-class` and `props.class`. */
const HOLDS_CLASSES = /^class(?:Name)?$|-class$|Class$/
/** These only mark an element for others, and have no style. */
const MARKER = /^(?:group|peer)(?:\/[\w-]+)?$/

/**
 * Fails a build with a class name that UnoCSS does not know, or that is not in the built CSS. UnoCSS itself
 * says nothing about either. It checks every file in which UnoCSS looks, and for the CSS those in the build.
 *
 * Class names stand in `class`, `:class`, `cn()` or `cva()`, or in a constant or function used there, of this
 * file or of another one of ours. Anything else is a mistake too, so that nothing goes unchecked.
 * @returns {import('vite').Plugin} for an app whose Vite uses UnoCSS
 */
export function checkClasses() {
  let context
  return {
    name: 'y3p:check-classes',
    configResolved({ plugins }) {
      context = plugins.find(({ name }) => name === 'unocss:api').api.getContext()
    },
    async writeBundle(_options, bundle) {
      await context.ready
      const { uno } = context
      const built = new Set(Array.from(this.getModuleIds(), id => id.replace(/\?.*/, ''))
        .filter(file => path.isAbsolute(file) && isOurs(file)))
      const css = classesOfCss(Object.values(bundle)
        .filter(({ fileName }) => fileName.endsWith('.css'))
        .map(({ source }) => source.toString())
        .join('\n'))

      const mistakes = new Set()
      const read = reader()
      for (const file of new Set([
        ...built,
        ...fs.globSync(uno.userConfig.content.pipeline.include).filter(isOurs),
      ])) {
        const found = read(file)
        for (const mistake of found.mistakes)
          mistakes.add(mistake)
        for (const { name, at } of found.names) {
          if (MARKER.test(name))
            continue
          if (!await uno.parseToken(name))
            mistakes.add(`${at}: "${name}" is no class of UnoCSS`)
          else if (built.has(file) && !css.has(name))
            mistakes.add(`${at}: "${name}" is not in the built CSS`)
        }
      }
      if (mistakes.size)
        throw new Error(`Wrong class names:\n${[...mistakes].join('\n')}`)
    },
  }
}

function isOurs(file) {
  return /\.(?:ts|vue)$/.test(file) && !file.includes('/node_modules/') && fs.existsSync(file)
}

/** The whole names of all classes in a style sheet, without their escapes. */
function classesOfCss(css) {
  const names = css.matchAll(/\.((?:\\[0-9a-f]{1,6}\s?|\\[^0-9a-f]|[\w-]|[^\0-\x7F])+)/gi)
  return new Set(Array.from(names, ([, name]) =>
    name.replace(/\\(?:([0-9a-f]{1,6})\s?|(.))/gi, (_, code, character) => code
      ? String.fromCodePoint(Number.parseInt(code, 16))
      : character)))
}

/** Gives a function that finds the class names in a file. It keeps what it has parsed. */
function reader() {
  const modules = new Map()

  function open(file) {
    if (!modules.has(file))
      modules.set(file, parseFile(file))
    return modules.get(file)
  }

  /** The values of a name in a file, also if it is imported there. */
  function find(file, name, seen = new Set()) {
    const key = `${file} ${name}`
    if (!file || seen.has(key))
      return []
    seen.add(key)
    const { values, links } = open(file)
    return [
      ...values.get(name) ?? [],
      ...links
        .filter(link => link.name === name || link.name === '*')
        .flatMap(link => find(
          link.from === undefined
            ? file
            : resolve(file, link.from),
          link.name === '*'
            ? name
            : link.original,
          seen,
        )),
    ]
  }

  return (start) => {
    const names = []
    const mistakes = []
    const visited = new Set()

    function add(text, { file }) {
      for (const name of expandVariantGroup(text, [':']).split(/\s+/).filter(Boolean))
        names.push({ name, at: file })
    }

    /**
     * Finds the class names in an expression. The keys of an object are class names, but with `inValues` its
     * values are. `origin` is where this left the first expression, for the message.
     */
    function collect(node, place, inValues = false, origin = null) {
      const again = (next, values = inValues) => collect(next, place, values, origin)
      const lost = () => {
        const { node: at, place: { file, text } } = origin ?? { node, place }
        mistakes.push(`${file}: \`${text.slice(at.start, at.end)}\` cannot be followed. Write the class names here, in a constant, in cn() or in cva()`)
      }
      const follow = (name, values) => {
        const found = find(place.file, name)
        if (!found.length)
          return lost()
        for (const value of found) {
          const step = `${value.node.start} ${value.place.file} ${values}`
          if (visited.has(step))
            continue
          visited.add(step)
          collect(value.node, value.place, values, origin ?? { node, place })
        }
      }

      switch (node?.type) {
        // An empty place in an array
        case undefined:
        case 'NullLiteral':
        case 'BooleanLiteral':
          return
        case 'StringLiteral':
          return add(node.value, place)
        case 'TemplateLiteral':
          if (!node.expressions.length)
            return add(node.quasis[0].value.cooked, place)
          return pieces(node, place)
        case 'BinaryExpression':
          return node.operator === '+'
            ? pieces(node, place)
            : lost()
        case 'ConditionalExpression':
          again(node.consequent)
          return again(node.alternate)
        case 'LogicalExpression':
          if (node.operator !== '&&')
            again(node.left)
          return again(node.right)
        case 'ArrayExpression':
          return node.elements.forEach(element => again(element))
        case 'SpreadElement':
          return again(node.argument)
        case 'ObjectExpression':
          for (const property of node.properties) {
            if (property.type !== 'ObjectProperty')
              again(property)
            else if (inValues)
              again(property.value)
            else if (property.computed)
              again(property.key)
            else
              add(property.key.name ?? String(property.key.value), place)
          }
          return
        case 'TSAsExpression':
        case 'TSSatisfiesExpression':
        case 'TSNonNullExpression':
          return again(node.expression)
        case 'ArrowFunctionExpression':
        case 'FunctionExpression':
        case 'FunctionDeclaration':
          if (node.body.type !== 'BlockStatement')
            return again(node.body)
          return walk(node.body, {
            enter(inner) {
              if (/Function/.test(inner.type))
                this.skip()
              else if (inner.type === 'ReturnStatement')
                again(inner.argument)
            },
          })
        case 'Identifier':
          return node.name === 'undefined'
            ? undefined
            : follow(node.name, inValues)
        case 'MemberExpression':
        case 'OptionalMemberExpression':
          // Given from outside, where it is checked
          if (!node.computed && HOLDS_CLASSES.test(node.property.name))
            return
          return collect(node.object, place, true, origin ?? { node, place })
        case 'CallExpression':
          if (node.callee.type !== 'Identifier')
            return lost()
          switch (node.callee.name) {
            case 'cn':
              return node.arguments.forEach(argument => again(argument, false))
            case 'cva': {
              const [base, options] = node.arguments
              again(base, false)
              if (!options)
                return
              if (!isPlainObject(options))
                return mistakes.push(`${place.file}: \`${place.text.slice(options.start, options.end)}\` cannot be followed. Write the options of cva() as a plain object there`)
              // `scan` finds the classes of `compoundVariants`.
              return again(options.properties.find(({ key }) => (key.name ?? key.value) === 'variants')?.value, true)
            }
            case 'computed':
              return again(node.arguments[0])
            default:
              return follow(node.callee.name, inValues)
          }
        default:
          return lost()
      }
    }

    function pieces(node, { file, text }) {
      mistakes.push(`${file}: \`${text.slice(node.start, node.end)}\` is made of pieces. UnoCSS finds only whole class names`)
    }

    /** Every place in a piece of code that holds class names. */
    function scan(root, place) {
      walk(root, {
        enter(node, parent) {
          if (node.type === 'CallExpression' && ['cn', 'cva'].includes(node.callee.name)) {
            collect(node, place)
          }
          else if (node.type === 'ObjectProperty' && parent.type === 'ObjectExpression' && !node.computed
            && HOLDS_CLASSES.test(node.key.name ?? node.key.value)) {
            collect(node.value, place)
          }
        },
      })
    }

    const { scripts, expressions, attributes } = open(start)
    for (const { node, place } of [
      ...scripts,
      ...expressions,
    ])
      scan(node, place)
    for (const { name, text, expression } of attributes) {
      if (text !== undefined) {
        add(text, { file: start })
        continue
      }
      const place = { file: start, text: expression }
      const node = babelParse(expression, {
        plugins: ['typescript'],
      }).program.body[0].expression
      if (HOLDS_CLASSES.test(name))
        collect(node, place)
      scan(node, place)
    }
    return { names, mistakes }
  }
}

function isPlainObject(node) {
  return node.type === 'ObjectExpression'
    && node.properties.every(property => property.type === 'ObjectProperty' && !property.computed)
}

/** The file of an import, if it is one of ours. */
function resolve(file, from) {
  if (from.startsWith('.')) {
    const target = path.resolve(path.dirname(file), from)
    return [target, `${target}.ts`, `${target}/index.ts`].find(isOurs)
  }
  try {
    return [
      createRequire(file).resolve(from),
    ].find(isOurs)
  }
  catch {}
}

/**
 * What the check needs of a file: its scripts, the attributes in its template that can hold class names, the
 * other expressions there, the constants and functions by name, and which names stand for one of another file.
 */
function parseFile(file) {
  const source = fs.readFileSync(file, 'utf8')
  const { script, scriptSetup, template } = file.endsWith('.vue')
    ? parse(source).descriptor
    : {
        script: { content: source },
      }

  const attributes = []
  const expressions = []
  // Vue has parsed all but single names, between two more characters.
  const keepExpression = ({ ast, content }) => ast && expressions.push({
    node: ast,
    place: { file, text: `(${content})` },
  })
  const elements = [template?.ast].filter(Boolean)
  // The list grows while it is read.
  for (const { props = [], children = [], content } of elements) {
    elements.push(...children)
    // Of `{{ }}`. That of a text is a string.
    if (content?.ast)
      keepExpression(content)
    for (const { name, value, arg, exp, forParseResult } of props) {
      if (exp) {
        if (name === 'bind')
          attributes.push({ name: arg?.content, expression: `(${exp.content})` })
        else
          keepExpression(forParseResult?.source ?? exp)
      }
      else if (value && HOLDS_CLASSES.test(name)) {
        attributes.push({ name, text: value.content })
      }
    }
  }

  const values = new Map()
  const links = []
  const scripts = [script, scriptSetup].filter(Boolean).map(({ content }) => ({
    node: babelParse(content, {
      sourceType: 'module',
      plugins: ['typescript'],
    }).program,
    place: { file, text: content },
  }))
  for (const { node: program, place } of scripts) {
    const keep = (name, node) => values.set(name, [
      ...values.get(name) ?? [],
      { node, place },
    ])
    walk(program, {
      enter(node) {
        if (node.type === 'VariableDeclaration' && node.kind === 'const') {
          for (const { id, init } of node.declarations) {
            if (id.type === 'Identifier' && init)
              keep(id.name, init)
          }
        }
        else if (node.type === 'FunctionDeclaration' && node.id) {
          keep(node.id.name, node)
        }
        else if (node.type === 'ImportDeclaration' || node.type === 'ExportNamedDeclaration') {
          for (const { local, imported, exported } of node.specifiers) {
            links.push(imported || !exported
              ? { name: local.name, original: imported?.name, from: node.source.value }
              : { name: exported.name, original: local.name, from: node.source?.value })
          }
        }
        else if (node.type === 'ExportAllDeclaration') {
          links.push({ name: '*', from: node.source.value })
        }
      },
    })
  }
  return {
    scripts,
    expressions,
    attributes,
    values,
    links,
  }
}
