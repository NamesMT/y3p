import type { SeenFile, SeenVault } from '../page/long'

// What the long random run knows: every value that the app said it saved, and every one that it said is gone. It
// has no part in the app, and knows nothing of its code.
//
// A value leaves `content` only through one of the functions below. Each limit that lets one go has a name in
// `Limit`, is written in the design or on the page where the user meets it, and is counted: see `limits`.

export interface Entry {
  kind: 'code' | 'password' | 'token'
  name: string
  account: string
  inTrash: boolean
  /** The newest first. */
  secrets: string[]
  notes: string[]
}
export type Content = Entry[]

export type Credential = { password: string } | { kit: string, password?: string }

export interface Kit {
  id: string
  code: string
  isStrict: boolean
}

export type Limit
  /** The core keeps 10 replaced versions of a secret. */
  = | 'an eleventh earlier version'
  /** Earlier copies and unsaved forms are only in the database: "The database doesn't open" says it. */
    | 'an unsaved form went with the database'
    | 'an earlier copy went with the database'
  /** Of the SQLite kind: `deleteDatabase` always fails for one with a damaged start. The app warns of it. */
    | 'a damaged database that Chrome cannot delete'

/** The part of a vault that a save changes, and a damage sets back. */
export interface State {
  name: string
  password: string
  kit: Kit | null
  removed: boolean
  content: Content
  /** What must not open anything any more. */
  old: Credential[]
  /** Of a state that a save leads to: the unsaved forms that end with it. */
  drops?: string[]
  /** The same: whether all earlier copies go with it. */
  dropsCopies?: boolean
}

export interface Known extends State {
  number: number
  /** What it also can be, because something ended while it was saved. The next look decides. */
  maybe: State[]
  /** The second copy may lack the last save until a page opens the vault again. */
  isBehind: boolean
  /** What the database has after a damage: `null` for nothing. The rest is in the second copy. */
  damage: { row: State | null } | null
  /** Values that are only in earlier copies, because the user went on with another state. */
  aside: Set<string>
  /** What was typed into forms that were not saved yet, and the entry, if the form is of one. */
  drafts: Map<string, string | null>
  /** What was typed into a form whose save was cut off. It can be in an unsaved form, and need not be. */
  typed: Set<string>
  /** What the user erased, cleared or discarded. `true`: also from the earlier copies. */
  gone: Map<string, boolean>
  /** What a damage brought back into this vault: the test did that, not the app. */
  returned: Set<string>
}

export function newVault(number: number, name: string, password: string): Known {
  return {
    number,
    name,
    password,
    kit: null,
    removed: false,
    content: [],
    old: [],
    maybe: [],
    isBehind: false,
    damage: null,
    aside: new Set(),
    drafts: new Map(),
    typed: new Set(),
    gone: new Map(),
    returned: new Set(),
  }
}

export function stateOf({ name, password, kit, removed, content, old }: State): State {
  return structuredClone({
    name,
    password,
    kit,
    removed,
    content,
    old,
  })
}

export function valuesOf(content: Content): string[] {
  return content.flatMap(({ secrets, notes }) => [
    ...secrets,
    ...notes,
  ])
}

const KEPT = 11

function textOf({ kind, name, account, inTrash, secrets, notes }: Entry): string {
  return JSON.stringify([
    kind,
    name,
    account,
    inTrash,
    secrets,
    notes,
  ])
}

/** As text, whatever the order of the entries. */
export const same = (content: Content): string => content.map(textOf).sort().join('\n')

export class Model {
  vaults: Known[] = []
  /** The numbers of those that were deleted for good. `true`: a damage of the whole database brought it back. */
  readonly deleted = new Map<number, boolean>()
  readonly limits = new Map<Limit, number>()

  let(limit: Limit, count = 1): void {
    if (count)
      this.limits.set(limit, (this.limits.get(limit) ?? 0) + count)
  }

  /** A new value in front of the others. */
  write(versions: string[], value: string): void {
    versions.unshift(value)
    this.let('an eleventh earlier version', versions.splice(KEPT).length)
  }

  /** From now on, this is what the vault has. */
  set(vault: Known, state: State): void {
    Object.assign(vault, stateOf(state), { maybe: [] })
    state.drops?.forEach(draft => vault.drafts.delete(draft))
    if (state.dropsCopies)
      vault.aside.clear()
    for (const value of [
      ...valuesOf(state.content),
      ...state.content.map(({ name }) => name),
    ]) {
      vault.aside.delete(value)
      vault.gone.delete(value)
    }
  }

  /** The user erased or cleared these. */
  forget(vault: Known, values: string[], alsoCopies: boolean): void {
    for (const value of values) {
      vault.gone.set(value, alsoCopies)
      vault.aside.delete(value)
      if (alsoCopies)
        vault.returned.delete(value)
    }
    // With the earlier copies, everything goes that was only there: the box says that they hold whole states.
    if (alsoCopies)
      vault.aside.clear()
  }

  /** What went when the database was lost or replaced. `left`: what an older one still has. */
  loseDatabase(vault: Known, left: { drafts: Set<string>, copies: Set<string> }): void {
    for (const draft of vault.drafts.keys()) {
      if (!left.drafts.has(draft)) {
        vault.drafts.delete(draft)
        this.let('an unsaved form went with the database')
      }
    }
    for (const value of vault.aside) {
      if (!left.copies.has(value)) {
        vault.aside.delete(value)
        this.let('an earlier copy went with the database')
      }
    }
  }

  /** Compares with what is on the device. Gives what is wrong. */
  check(seen: SeenVault[]): string[] {
    const wrong: string[] = []
    for (const { number } of seen) {
      if (this.deleted.get(number) === false)
        wrong.push(`Vault ${number} was deleted for good, and something of it is still here`)
      else if (!this.deleted.has(number) && !this.vaults.some(vault => vault.number === number))
        wrong.push(`Nobody made vault ${number}`)
    }
    for (const vault of this.vaults) {
      const found = seen.find(({ number }) => number === vault.number)
      const problems = found
        ? this.#checkVault(vault, found)
        : ['is not here at all']
      wrong.push(...problems.map(problem => `Vault ${vault.number} ${problem}`))
    }
    return wrong
  }

  #checkVault(vault: Known, { row, second, copies, drafts }: SeenVault): string[] {
    const wrong: string[] = []
    const newest = second.flatMap(file => file ?? []).sort((a, b) => b.save.count - a.save.count)[0] ?? null

    if (vault.maybe.length && row?.entries) {
      const found = [
        stateOf(vault),
        ...vault.maybe,
      ].find(state => isState(row, state))
      if (found) {
        // Which password it has now, `World` finds out.
        this.set(vault, {
          ...found,
          password: vault.password,
          kit: vault.kit,
          old: vault.old,
        })
      }
    }

    // What the app goes on with
    if (vault.damage) {
      const { damage } = vault
      if (damage.row
        ? !row || !isState(row, damage.row)
        : row) {
        wrong.push(`has something else in the damaged database than before: ${tell(row, damage.row)}`)
      }
      if (!newest || !isState(newest, vault))
        wrong.push(`lost what was only in its second copy: ${tell(newest, vault)}`)
    }
    else {
      if (!row || !isState(row, vault))
        wrong.push(`does not have what was saved: ${tell(row, vault)}`)
      if (!vault.isBehind && row && newest?.save.id !== row.save.id)
        wrong.push(`has a second copy that is not that of the last save: ${newest?.save.count} and not ${row.save.count}`)
    }

    // Earlier copies
    const kept = new Set(copies.flatMap(({ entries }) => entries
      ? valuesOf(entries)
      : []))
    for (const value of vault.aside) {
      if (kept.has(value))
        continue
      wrong.push(`lost ${value}, which was only in an earlier copy`)
      vault.aside.delete(value)
    }
    if (copies.some(({ entries }) => !entries))
      wrong.push('has an earlier copy that its key does not open')

    // Unsaved forms
    const text = drafts.join('\n')
    for (const value of vault.drafts.keys()) {
      if (!text.includes(value))
        wrong.push(`lost ${value}, which was in an unsaved form`)
    }
    if (drafts.includes(null))
      wrong.push('has an unsaved form that does not open')

    // What must be gone
    const here = [
      row,
      vault.damage ? null : newest,
    ].flatMap(file => file?.entries ?? [])
    const present = new Set([
      ...valuesOf(here),
      ...here.map(({ name }) => name),
    ])
    const inFiles = new Set([
      ...second,
      ...copies,
    ].flatMap(file => file?.entries
      ? [
          ...valuesOf(file.entries),
          ...file.entries.map(({ name }) => name),
        ]
      : []))
    for (const [value, alsoCopies] of vault.gone) {
      if (vault.returned.has(value))
        continue
      if (present.has(value) || text.includes(value))
        wrong.push(`still has ${value}, which the user erased`)
      else if (alsoCopies && inFiles.has(value))
        wrong.push(`still has ${value} in an earlier copy or an older file, which the user erased there too`)
    }
    return wrong
  }
}

/** Whether a file has exactly this. */
function isState(file: SeenFile & { removed?: boolean }, state: State): boolean {
  return file.entries !== null && same(file.entries) === same(state.content) && file.name === state.name && file.removed === state.removed
}

/** The difference, for whoever looks for the reason. All values are invented. */
function tell(file: (SeenFile & { removed?: boolean }) | null, state: State | null): string {
  if (!file)
    return 'there is nothing'
  if (!file.entries)
    return 'its key does not open it'
  const has = file.entries.map(textOf)
  const wants = state?.content.map(textOf) ?? []
  return JSON.stringify({
    ...file.name !== state?.name && {
      name: [file.name, state?.name],
    },
    ...file.removed !== state?.removed && {
      removed: [file.removed, state?.removed],
    },
    tooMuch: has.filter(entry => !wants.includes(entry)),
    lacking: wants.filter(entry => !has.includes(entry)),
  })
}
