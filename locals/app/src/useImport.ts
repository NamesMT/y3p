import type { Box, CameraState, FoundCode, ImportReason, ImportRow, ImportSource, ReadProblem } from '@local/ui'
import type { Found, Item, Refused } from '@y3p/import'
import type { Forms } from './drafts'
import type { Parts } from './import/parts'
import type { Codes, Read } from './import/reader'
import type { Review } from './import/review'
import type { SavedCode } from './useNewCode'
import type { Vaults } from './vault/client'
import { t } from '@local/locales'
import { toast } from '@local/ui'
import { toUtf8 } from '@y3p/core'
import { computed, onBeforeUnmount, shallowReactive, shallowRef, watch } from 'vue'
import { camera } from './import/camera'
import { codesProblem, codesToPick, joinPasswords, readProblem } from './import/join'
import { foundIn, joinParts, partsOf, placesOf } from './import/parts'
import { FILE_LIMIT, PICTURE_LIMIT, readOnce } from './import/reader'
import { review } from './import/review'
import { addErrorText } from './import/texts'
import { useNewCode } from './useNewCode'
import { untilLocked } from './vault/locked'
import { codeOf, wipe } from './vault/protocol'
import { errorText } from './vault/texts'

/** What the full page does with it: the user draws a box around the code, or it reads an export with many. */
export type Purpose = 'box' | 'export'

export type PictureState
  /** The page was opened for a picture. */
  = | { state: 'waiting' }
  /** The page calls `drop` when it has read it. That wipes it, as do a vault that locks, 3 minutes and the signal. */
    | { state: 'here', purpose: Purpose, vault: number | null, picture: Uint8Array<ArrayBuffer>, drop: () => void }
  /** None came: the popup was closed too early. */
    | { state: 'missing' }
  /** It waited for 3 minutes, or a vault locked: the page takes it off the screen. */
    | { state: 'dropped' }

/** Shows each new state until the signal, which wipes what is there. */
export type ReceivePictures = (vaults: Pick<Vaults, 'views'>, show: (state: PictureState) => void, signal: AbortSignal) => void

/** For the full page, from its start on: what a popup hands over. The page sets it to `null` when it is read. */
export function usePictures(vaults: Vaults, receive?: ReceivePictures) {
  const picture = shallowRef<PictureState | null>(null)
  const stop = new AbortController()
  receive?.(vaults, state => picture.value = state, stop.signal)
  onBeforeUnmount(() => stop.abort())
  return picture
}

type Handed = Extract<PictureState, { state: 'here' }>

type Step = 'sources' | 'camera' | 'file' | 'password' | 'review' | 'done'

interface Options {
  vaults: Vaults
  forms: Forms
  number: number
  /** What a popup handed over */
  picture: () => PictureState | null
  /** The page may forget the picture. */
  pictureDone: () => void
  /** What the user has clicked in the list, while that is on the screen */
  chosen: () => readonly number[] | undefined
  saved: (code: SavedCode) => void
  close: () => void
}

/**
 * An import into one vault, from the first choice to the result. A box in a handed picture, and the form of a
 * single code, stand before the step that the user is at, and lead back to it.
 */
export function useImport({ vaults, forms, number, picture, pictureDone, chosen, saved, close }: Options) {
  const state = shallowReactive({
    step: null as Step | null,
    source: 'codes' as ImportSource,
    problem: null as ReadProblem | null,
    /** A picture, link or file */
    reading: false,
    camera: 'off' as CameraState,
    stream: null as MediaStream | null,
    fileName: '',
    wrongPassword: false,
    rows: [] as ImportRow[],
    /** Columns or lists of a file that y3p does not read */
    unread: [] as string[],
    /** Another one if the list must forget the clicks of the user */
    list: 0,
    /** How many entries may need another password */
    locked: 0,
    saving: false,
    /** Gives the text, in the language of the moment. */
    saveProblem: null as (() => string) | null,
    added: [] as readonly number[],
    bitmap: null as ImageBitmap | null,
    boxProblem: null as ReadProblem | null,
    /** Several in a box */
    codes: [] as FoundCode[],
  })

  /** The vault locks, or the user leaves. */
  const stop = untilLocked(vaults, number)
  const isOver = () => stop.signal.aborted

  // What was read. All of it is wiped at the end.

  let file: File | null = null
  let hadPassword = false
  let found: Found | null = null
  let list: Review | null = null
  const parts = shallowRef<Parts>([])
  /** The parts of the same export that are saved already, counted from 1 */
  const before = shallowRef<{ export: number, count: number, scanned: number[] } | null>(null)
  /** What the user wants otherwise than the list does at first */
  const choices = new Map<Item | Refused, boolean>()
  /** `chosen` of each row, as the list has it at first */
  let defaults: boolean[] = []
  let picks: Item[] = []

  const scanned = computed(() => {
    const now = partsOf(parts.value)
    return before.value
      ? {
          scanned: [
            ...before.value.scanned,
            ...now?.scanned ?? [],
          ],
          count: before.value.count,
        }
      : now
  })

  /** Forgets what was read and is not saved. */
  function drop(): void {
    list?.giveUp()
    list = null
    wipe(found)
    found = null
    wipe(parts.value)
    parts.value = []
    choices.clear()
    file = null
    state.rows = []
    state.unread = []
    state.locked = 0
  }

  stop.signal.addEventListener('abort', () => {
    stopReading()
    stopCamera()
    drop()
    before.value = null
    dropPicks()
    dropBitmap()
    close()
  })
  onBeforeUnmount(() => stop.abort())

  function goTo(step: Step | null): void {
    stopReading()
    stopCamera()
    state.problem = null
    state.wrongPassword = false
    state.step = step
    if (!step)
      stop.abort()
  }

  // Reading. Only the last thing that the user gave counts.

  let reading: AbortController | undefined
  function stopReading(): void {
    reading?.abort()
    reading = undefined
    state.reading = false
  }
  async function read<T>(run: (signal: AbortSignal) => Promise<T>): Promise<T | null> {
    stopReading()
    const mine = reading = new AbortController()
    state.reading = true
    try {
      const answer = await run(mine.signal)
      if (!mine.signal.aborted)
        return answer
      wipe(answer)
      return null
    }
    catch (error) {
      if (mine.signal.aborted)
        return null
      throw error
    }
    finally {
      if (reading === mine)
        stopReading()
    }
  }

  // The form of a single code

  const code = useNewCode(forms, (result) => {
    // The list or the parts of an export wait behind it.
    const isWaiting = state.step === 'review' || (state.step === 'camera' && scanned.value !== null)
    if (result && !isWaiting)
      saved(result)
    else if (result)
      toast(t('import.codeSaved'))
    else if (!state.step)
      goTo(null)
  })
  /** `false`: it needs the list. */
  async function openForm(item: Item): Promise<boolean> {
    try {
      return await code.open(item, number)
    }
    catch {
      state.problem = 'failed'
      return false
    }
  }

  /** `false`: nothing new came of it, and `state.problem` says why. */
  function take(codes: readonly Read[]): boolean {
    const all = codes.flatMap(code => 'found' in code
      ? code.found
      : [])
    const plain = all.filter(({ part }) => !part)
    const answers = all.filter(({ part }) => part).map(addPart)
    state.problem = answers.includes('added')
      ? null
      : answers[0] as ReadProblem | undefined ?? (plain.length
        ? null
        : codesProblem(codes))
    if (!scanned.value) {
      if (plain.length)
        void offer(foundIn(plain))
      return plain.length > 0
    }
    if (plain.length) {
      wipe(plain)
      state.problem ??= 'otherExport'
    }
    if (!answers.includes('added'))
      return false
    if (scanned.value.scanned.length < scanned.value.count)
      return false
    void reviewParts()
    return true
  }

  function addPart(one: Found): 'added' | 'repeated' | 'otherExport' {
    const { index, count, export: id } = one.part!
    if (before.value && (before.value.export !== id || before.value.count !== count)) {
      wipe(one)
      return 'otherExport'
    }
    if (before.value?.scanned.includes(index + 1)) {
      wipe(one)
      return 'repeated'
    }
    const joined = joinParts(parts.value, one)
    if (typeof joined === 'string')
      return joined
    parts.value = joined
    return 'added'
  }

  /** A single code gets the small form, and everything else the list. */
  async function offer(what: Found): Promise<void> {
    const [item] = what.entries
    if (what.entries.length === 1 && !what.refused.length && await openForm(item!))
      return
    if (!isOver() && !code.form.value && state.problem !== 'failed')
      await showOnly(what)
  }

  // The camera, pictures and links

  let scanning: AbortController | undefined
  function stopCamera(): void {
    scanning?.abort()
    scanning = undefined
    state.stream = null
    state.camera = 'off'
  }
  async function startCamera(): Promise<void> {
    stopReading()
    stopCamera()
    const mine = scanning = new AbortController()
    state.problem = null
    state.camera = 'asking'
    let end: CameraState | 'read' | 'failed' = 'failed'
    try {
      end = await camera('login', (stream) => {
        state.stream = stream
        state.camera = 'on'
      }, take, mine.signal)
    }
    catch {}
    // Stopped by the user, or started again
    if (scanning !== mine)
      return
    stopCamera()
    if (end === 'failed')
      state.problem = 'failed'
    else if (end !== 'read')
      state.camera = end
  }

  async function openPicture(from: 'file' | 'page', source: Blob | Uint8Array<ArrayBuffer>, box?: Box): Promise<Codes | null> {
    return await read(signal => readOnce({
      type: 'picture',
      want: 'login',
      from,
      picture: source,
      box,
    }, PICTURE_LIMIT, signal))
  }
  function takeAnswer(answer: Codes | null): void {
    if (!answer)
      return
    if ('problem' in answer)
      state.problem = readProblem(answer.problem, 'picture')
    else
      take(answer.codes)
  }

  async function openLink(text: string): Promise<void> {
    const typed = toUtf8(text.trim())
    state.problem = null
    const answer = await read(signal => readOnce({ type: 'text', text: typed }, PICTURE_LIMIT, signal))
    typed.fill(0)
    if (!answer)
      return
    if ('problem' in answer)
      state.problem = readProblem(answer.problem, 'link')
    else
      take([answer])
  }

  // Files

  async function readFile(password: string | null): Promise<Read | null> {
    const typed = password === null
      ? null
      : toUtf8(password)
    const source = file!
    try {
      return await read(signal => readOnce({ type: 'file', file: source, password: typed }, FILE_LIMIT, signal))
    }
    finally {
      typed?.fill(0)
    }
  }

  async function openFile(password: string | null): Promise<void> {
    state.problem = null
    state.wrongPassword = false
    const answer = await readFile(password)
    if (!answer)
      return
    if ('found' in answer) {
      hadPassword = password !== null
      return await showOnly(answer.found)
    }
    if (answer.problem === 'NeedsPassword') {
      state.step = 'password'
    }
    else if (answer.problem === 'WrongPassword') {
      state.wrongPassword = true
    }
    else {
      goTo('file')
      state.problem = readProblem(answer.problem, 'file')
    }
  }
  /** Only a file of authenticator.cc can have several. An entry that did not open looks like a damaged one. */
  const mayBeLocked = ({ reason }: Refused) => hadPassword && state.source === 'authenticator' && reason === 'unreadable'
  function reasonOf(one: Refused): ImportReason {
    if (mayBeLocked(one))
      return 'password'
    return one.reason === 'secret' && state.source === 'authenticator' && file && !/\.json$/i.test(file.name)
      ? 'secretInText'
      : one.reason
  }

  // The list

  /** `what` belongs to this now. */
  async function showList(what: Found): Promise<boolean> {
    const next = review(vaults, number, what, reasonOf)
    let rows
    try {
      rows = await next.look()
    }
    catch (error) {
      if (!isOver()) {
        const code = codeOf(error)
        state.problem = 'failed'
        state.saveProblem = () => errorText(code)
      }
      return false
    }
    if (isOver())
      return false
    found = what
    list = next
    showRows(rows)
    state.unread = what.unread?.map(name => new TextDecoder().decode(name)) ?? []
    state.locked = what.refused.filter(mayBeLocked).length
    state.saveProblem = null
    if (state.step !== 'review')
      goTo('review')
    return true
  }

  /** The same for what nothing else holds */
  async function showOnly(what: Found): Promise<void> {
    if (!await showList(what))
      wipe(what)
  }

  function showRows(rows: ImportRow[]): void {
    const places = placesOf(found!)
    defaults = rows.map(({ chosen }) => chosen)
    state.rows = rows.map(row => ({
      ...row,
      chosen: choices.get(places[row.index]!) ?? row.chosen,
    }))
  }

  /** Before the list goes away for a while. Only a real choice is kept: what the list proposes can change with another part. */
  function keepChoices(chosen: readonly number[]): void {
    const isChosen = new Set(chosen)
    placesOf(found!).forEach((place, index) => {
      if (isChosen.has(index) === defaults[index])
        choices.delete(place)
      else
        choices.set(place, isChosen.has(index))
    })
  }

  async function reviewParts(): Promise<void> {
    // The rest of an export of which some is saved, and nothing more was scanned
    if (!parts.value.length)
      return goTo('done')
    await showList(foundIn(parts.value))
  }

  async function tryPassword(password: string): Promise<void> {
    state.wrongPassword = false
    const answer = await readFile(password)
    if (!answer)
      return
    if ('problem' in answer) {
      if (answer.problem === 'WrongPassword')
        state.wrongPassword = true
      else
        state.saveProblem = () => t('import.notReadAgain')
      return
    }
    const joined = joinPasswords(found!, answer.found)
    if (!joined)
      state.saveProblem = () => t('import.fileChanged')
    else if (joined.refused.filter(mayBeLocked).length === state.locked)
      state.wrongPassword = true
    else
      await showList(joined)
  }

  async function restore(index: number): Promise<void> {
    const from = list!
    state.saveProblem = null
    try {
      await from.restore(index)
      const rows = await from.look()
      if (list === from)
        showRows(rows)
    }
    catch (error) {
      const code = codeOf(error)
      if (!isOver())
        state.saveProblem = () => errorText(code)
    }
  }

  async function add(chosen: readonly number[]): Promise<void> {
    if (state.saving)
      return
    stopReading()
    state.saving = true
    state.saveProblem = null
    try {
      await list!.add(chosen)
    }
    catch (error) {
      if (!isOver())
        await notAdded(codeOf(error), chosen)
      return
    }
    finally {
      state.saving = false
    }
    if (isOver())
      return
    state.added = chosen
    const [first] = parts.value
    if (first) {
      const { export: id, count } = first.part
      before.value = { export: id, count, scanned: scanned.value!.scanned }
    }
    // The rows stay for the result.
    const { rows, unread } = state
    drop()
    Object.assign(state, { rows, unread })
    goTo('done')
  }

  async function notAdded(code: ReturnType<typeof codeOf>, chosen: readonly number[]): Promise<void> {
    state.saveProblem = () => addErrorText(code)
    if (code !== 'NotKnown')
      return
    keepChoices(chosen)
    const places = placesOf(found!)
    let rows
    try {
      rows = await list!.look()
    }
    catch {
      if (isOver())
        return
      // Nobody knows what is saved, so nothing is chosen until the user has looked.
      rows = state.rows.map(row => ({ ...row, chosen: false }))
      state.saveProblem = () => errorText(code)
      choices.clear()
    }
    if (isOver())
      return
    // Those that were saved must not be added again.
    rows.filter(({ already }) => already === 'same').forEach(({ index }) => choices.delete(places[index]!))
    showRows(rows)
    state.list++
  }

  // What a popup handed over

  let last: Handed | null = null
  watch([
    picture,
    () => state.saving,
  ], ([now, isSaving]) => {
    if (now === last || isSaving)
      return
    dropBitmap()
    last = now?.state === 'here'
      ? now
      : null
    if (!last)
      return
    const kept = chosen()
    if (found && kept)
      keepChoices(kept)
    if (last.purpose === 'box')
      void drawBox(last)
    else
      void readExport(last)
  }, { immediate: true })

  function dropBitmap(): void {
    state.bitmap?.close()
    state.bitmap = null
    state.boxProblem = null
  }

  async function drawBox(handed: Handed): Promise<void> {
    const bitmap = await createImageBitmap(new Blob([handed.picture])).catch(() => null)
    if (last !== handed || isOver())
      return bitmap?.close()
    state.bitmap = bitmap
    if (!bitmap)
      closePicture()
  }

  function closePicture(): void {
    last?.drop()
    last = null
    dropBitmap()
    pictureDone()
  }

  async function readExport(handed: Handed): Promise<void> {
    // Another import is not mixed with it. Its file is still there.
    if (state.step !== 'done' && !scanned.value)
      drop()
    goTo('camera')
    state.source = 'google'
    const answer = await openPicture('page', handed.picture)
    if (last === handed)
      closePicture()
    takeExport(answer)
  }
  function takeExport(answer: Codes | null): void {
    if (!answer)
      return
    // After a finished import, this can be a new one.
    const isSame = 'codes' in answer && answer.codes.some(code => 'found' in code && code.found.part?.export === before.value?.export)
    if (before.value && !parts.value.length && !isSame)
      before.value = null
    takeAnswer(answer)
  }

  async function readBox(box: Box): Promise<void> {
    const handed = last!
    state.boxProblem = null
    const answer = await openPicture('page', handed.picture, box)
    if (!answer || last !== handed)
      return wipe(answer)
    if ('problem' in answer) {
      state.boxProblem = readProblem(answer.problem, 'picture')
      return
    }
    const all = answer.codes.flatMap(code => 'found' in code
      ? code.found
      : [])
    if (all.some(({ part }) => part)) {
      closePicture()
      if (!scanned.value)
        drop()
      goTo('camera')
      state.source = 'google'
      takeExport(answer)
      return
    }
    picks = all.flatMap(({ entries }) => entries)
    if (!picks.length) {
      state.boxProblem = all.length
        ? 'unsupported'
        : codesProblem(answer.codes)
    }
    else {
      const found = codesToPick(answer.codes)
      if (found.length === 1)
        await pick(0)
      else
        state.codes = found
    }
  }

  function dropPicks(): void {
    wipe(picks)
    picks = []
    state.codes = []
  }
  async function pick(index: number): Promise<void> {
    const [item] = picks.splice(index, 1)
    if (!item)
      return
    const isOpen = await openForm(item)
    dropPicks()
    if (isOver())
      return
    if (isOpen)
      closePicture()
    else
      state.boxProblem = 'failed'
  }

  return {
    state,
    parts: scanned,
    code,
    isGone: computed(() => ['missing', 'dropped'].includes(picture()?.state ?? '')),

    begin: () => goTo('sources'),
    choose(source: ImportSource) {
      state.source = source
      goTo(source === 'google' || source === 'codes'
        ? 'camera'
        : 'file')
    },
    /** One step back, or out. */
    back() {
      if (state.step === 'password')
        return goTo('file')
      if (state.step === 'camera' && list)
        return void reviewParts()
      if (state.step === 'camera' && before.value && !parts.value.length)
        return goTo('done')
      drop()
      before.value = null
      goTo('sources')
    },
    cancel: () => goTo(null),

    startCamera,
    stopCamera,
    async openPicture(source: File) {
      state.problem = null
      takeAnswer(await openPicture('file', source))
    },
    openLink,
    /** For another export. The camera gives a code that it still sees only to a new scan. */
    restart() {
      const wasOn = state.camera === 'on'
      drop()
      before.value = null
      goTo('camera')
      if (wasOn)
        void startCamera()
    },
    reviewParts,

    async openFile(source: File) {
      file = source
      state.fileName = source.name
      await openFile(null)
    },
    openWith: (password: string) => openFile(password),

    tryPassword,
    restore,
    add,
    scanMore(chosen?: readonly number[]) {
      if (chosen)
        keepChoices(chosen)
      goTo('camera')
    },

    readBox,
    pick,
    cancelPick: dropPicks,
    closeBox() {
      closePicture()
      if (!state.step)
        goTo(null)
    },
  }
}
