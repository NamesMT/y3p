import type { CloudType, ConnectChoice, DeviceView, EntryView, FollowerView, GoingView, JoinChoice, PairingView, RemovedDevicesView, S3Values, StorageType, SyncFailure } from '@local/ui'
import type { ShallowRef } from 'vue'
import type { NewPlace, SyncResult } from './sync/calls'
import type { JoinFrom } from './sync/join'
import type { Account } from './sync/login'
import type { GivenAnswer } from './sync/merge'
import type { NewLogin, UpdatePreview } from './sync/move'
import type { Said } from './sync/texts'
import type { PreparedJoin, Vaults } from './vault/client'
import type { VaultErrorCode } from './vault/protocol'
import { t } from '@local/locales'
import { deviceNameOf, failureText, toast, vaultName, whereText } from '@local/ui'
import { toUtf8 } from '@y3p/core'
import { onScopeDispose, ref, shallowRef, watch } from 'vue'
import { attempts } from './attempts'
import { copy } from './clipboard'
import { download } from './download'
import { asked } from './keys/ask'
import { triesText } from './page/backup/texts'
import { deviceName } from './page/device'
import { platform } from './platform'
import { onComputerLock } from './session/locking'
import { CLOUD_ADDRESS, readAddress } from './sync/names'
import { withPermission } from './sync/permission'
import { takeQuestion } from './sync/question'
import { bucketAddress, wrongSetting } from './sync/s3'
import { loginFor, renewBriefly, signIn } from './sync/sign-in'
import { joinText, leaveText, moveText, notEmptyText, pairingText, removeText, signInText, stopText, updateText } from './sync/texts'
import { codeOf } from './vault/protocol'
import { errorText } from './vault/texts'

/** An update code, as typed */
interface Typed { code: string, password: string }

interface NotSignedIn { said: Said }

interface OfVault {
  number: number
  name: string
}

/** One page about sync, in place of everything else. */
export type SyncStep
  /** `from`: where the vault is now, if it moves. */
  = | OfVault & { type: 'connect', isDone: boolean, from: string | null }
    | OfVault & { type: 'move', storage: StorageType, address: string, isMoving: boolean, isFollowing: boolean, found: UpdatePreview & Typed | null }
  /** Like `pairing` below, `given` is only here. */
    | OfVault & { type: 'updates', storage: StorageType, isDone: boolean, devices: FollowerView[], given: PairingView & { device: string | null } | null }
  /** `pairing` is only here, for the time that it is on the screen. */
    | OfVault & { type: 'addDevice', storage: StorageType, pairing: PairingView | null }
    | { type: 'join', device: string, joining: PreparedJoin | null, isStrict: boolean, code: string, /** Another one empties the form. */ round: number }
    | OfVault & { type: 'going', going: GoingView[], removals: Map<string, 'trashed' | 'erased'>, /** To earlier questions about the same */ given: GivenAnswer[], tooLarge: boolean }
    | OfVault & { type: 'devices', storage: StorageType, old: StorageType | null, devices: DeviceView[] | null, removed: RemovedDevicesView | null, changed: string[] }
    | OfVault & { type: 'stop', storage: StorageType, how: 'here' | 'everywhere' | 'delete' }
  /** For the master password, before `go` */
    | OfVault & { type: 'ask', go: () => void }
    | OfVault & { type: 'access', what: 'password' | 'kit' }

type ConnectProblem = SyncFailure | 'denied' | 'failed' | 'same' | Said | { wrong: 'server' | keyof S3Values }

function deniedText(): Said {
  return {
    title: t('syncSetup.deniedTitle'),
    text: t('syncSetup.deniedJoin'),
  }
}

/** What a sync came to, if that is not what was wanted. */
function failureOf(result: SyncResult): SyncFailure | 'ask' | 'stopped' | null {
  switch (result.type) {
    case 'failed':
      return result.why
    case 'ask':
    case 'stopped':
      return result.type
    default:
      return null
  }
}

/** The same for what deletes files. */
function notDeleted(result: SyncResult) {
  return result.type === 'stopped' && result.why === 'newerVersion'
    ? result.why
    : failureOf(result)
}

/** Connecting, adding a device, joining, and what sync asks. `show` goes to a vault. */
export function useSync(vaults: Vaults, step: ShallowRef<SyncStep | null>, { show, setPassword, makeKit }: {
  show: (number: number) => void
  /** To the pages that make another one */
  setPassword: (number: number) => void
  makeKit: (number: number) => void
}) {
  const working = ref(false)
  const problem = shallowRef<Said | null>(null)
  const connectProblem = shallowRef<ConnectProblem | null>(null)
  const wrongMove = ref<'code' | 'address' | null>(null)
  const wrongJoin = ref<'pairing' | 'address' | keyof S3Values | null>(null)
  function clearProblems(): void {
    problem.value = null
    connectProblem.value = null
    wrongJoin.value = null
    wrongMove.value = null
  }
  const { attempt, giveUp } = attempts(working, clearProblems)
  const owner = asked(vaults)

  const viewOf = (number: number) => vaults.views.value.find(view => view.number === number)
  const ofVault = (number: number): OfVault => ({
    number,
    name: vaultName(viewOf(number) ?? { number, name: null }),
  })

  /** What this page tried last, while the form is open. Once a storage may know the vault, only the same can go on. */
  let tried: { number: number, choice: string, attempt: string } | null = null

  /** While this page asks which entries stay */
  let endQuestion: (() => void) | null = null

  function set(next: SyncStep | null): void {
    const before = step.value
    if (before?.type === 'going' && next?.type !== 'going')
      vaults.forgetQuestion(before.number)
    if (next?.type !== 'going') {
      endQuestion?.()
      endQuestion = null
    }
    if (before?.type === 'join' && !(next?.type === 'join' && next.joining === before.joining))
      before.joining?.cancel()
    step.value = next
    clearProblems()
  }
  /** To the next page of the same task: the password that was typed for it stays. */
  function goOn(): void {
    platform.signIn.cancel?.()
    giveUp()
    tried = null
    // Whoever did not sign in after all leaves the permission for it.
    if (step.value?.type === 'connect' || step.value?.type === 'join')
      vaults.release()
    set(null)
  }
  function leave(): void {
    goOn()
    owner.forget()
  }

  /** Before what somebody else at this computer could use to get or to end the sync of a vault. */
  function ask(number: number, go: () => void): void {
    goOn()
    if (owner.has(number))
      return go()
    set({
      ...ofVault(number),
      type: 'ask',
      go,
    })
  }
  async function checkOwner(password: string): Promise<void> {
    const { number, go } = step.value as Extract<SyncStep, { type: 'ask' }>
    await attempt(() => owner.check(number, password), {
      done(refused) {
        if (refused) {
          problem.value = {
            title: '',
            text: refused(),
          }
        }
        else {
          owner.hold(number, password)
          go()
        }
      },
      failed: code => problem.value = {
        title: '',
        text: errorText(code),
      },
    })
  }

  /** Another page changed the password after it was typed here: asks for the new one, and then goes back to the page. */
  function asksAgain(code: VaultErrorCode, go?: () => void): boolean {
    if (code !== 'WrongCredential')
      return false
    const now = step.value as Extract<SyncStep, OfVault>
    owner.forget()
    ask(now.number, go ?? (() => set(now)))
    problem.value = {
      title: '',
      text: t('plainExport.wrongPassword'),
    }
    return true
  }

  // At once: a frozen page may do nothing after the handler that locks.
  watch(() => !!step.value && 'number' in step.value && !viewOf(step.value.number)?.open, isLost => isLost && leave(), { flush: 'sync' })
  addEventListener('pagehide', leave)
  /** For what was typed to join, when the computer locks: no vault that locks clears that page. */
  const stopListening = onComputerLock(() => {
    const now = step.value
    if (now?.type === 'join' && !now.joining) {
      // Not `set`: it would take away what says why the form is empty.
      step.value = { ...now, code: '', round: now.round + 1 }
    }
  })
  onScopeDispose(() => {
    stopListening()
    removeEventListener('pagehide', leave)
    leave()
  })

  // Signing in to Google or Microsoft, always in `withPermission` for it

  /** Without a window if the browser is signed in there. */
  async function signedIn(account: Account): Promise<NotSignedIn | null> {
    if ('token' in await loginFor(account, null)) {
      platform.signIn.cancel?.()
      return null
    }
    const result = await signIn(account.type, account)
    return 'why' in result
      ? {
          said: signInText(result.why, account.type, account.name),
        }
      : null
  }
  async function newCloud(type: CloudType): Promise<Extract<NewPlace, { type: 'cloud' }> | NotSignedIn> {
    const result = await signIn(type, null)
    return 'why' in result
      ? {
          said: signInText(result.why, type, null),
        }
      : { type: 'cloud', account: result }
  }

  // Connecting

  function startConnect(number: number, from: string | null = null): void {
    ask(number, () => set({
      ...ofVault(number),
      type: 'connect',
      isDone: false,
      from,
    }))
  }

  async function connect(choice: ConnectChoice): Promise<void> {
    const { number, from } = step.value as Extract<SyncStep, { type: 'connect' }>
    /** Only the service, until somebody is signed in */
    let place: NewPlace | CloudType
    let address: string
    if (choice.type === 'like') {
      address = vaults.sync(choice.vault).value!.address
      place = { type: 'server', address, invite: '' }
    }
    else if (choice.type === 'server') {
      const read = readAddress(choice.address)
      if (!read) {
        connectProblem.value = { wrong: 'server' }
        return
      }
      address = read
      place = { ...choice, address }
    }
    else if (choice.type === 'googleDrive' || choice.type === 'oneDrive') {
      address = CLOUD_ADDRESS[choice.type]
      place = choice.type
    }
    else {
      const settings = trimmed(choice.settings)
      const wrong = wrongSetting(settings)
      if (wrong) {
        connectProblem.value = { wrong }
        return
      }
      place = { type: 's3', settings }
      address = bucketAddress(settings)
    }
    if (from !== null) {
      return await move(number, address, async () => choice.type === 'like'
        ? { type: 'like', other: choice.vault }
        : typeof place === 'string'
          ? await newCloud(place)
          : place)
    }
    // Chrome asks only in the click itself.
    const now = JSON.stringify(choice)
    await attempt(() => withPermission(address, async () => {
      const to = typeof place === 'string'
        ? await newCloud(place)
        : place
      if ('said' in to)
        return to
      // What was tried before can be the wrong address.
      if (tried && tried.choice !== now) {
        await vaults.giveUp(tried.number, tried.attempt)
        tried = null
      }
      tried ??= {
        number,
        choice: now,
        attempt: crypto.randomUUID(),
      }
      return choice.type === 'like'
        ? await vaults.connectLike(number, choice.vault, tried.attempt, owner.typed(number))
        : await vaults.connect(number, to, tried.attempt, owner.typed(number))
    }), {
      done(result) {
        if (!result) {
          connectProblem.value = 'denied'
          return
        }
        if ('said' in result) {
          connectProblem.value = result.said
          return
        }
        if (result.type === 'synced') {
          tried = null
          return set({
            ...ofVault(number),
            type: 'connect',
            isDone: true,
            from: null,
          })
        }
        tellConnect(result)
      },
      failed(code) {
        if (!asksAgain(code))
          connectProblem.value = 'failed'
      },
    })
  }

  /** What did not work is not tried again without the user. */
  async function cancelConnect(): Promise<void> {
    const now = tried
    const before = step.value
    leave()
    if (before?.type === 'connect' && before.from !== null)
      return void await vaults.stayHere(before.number).catch(() => {})
    if (!now || !viewOf(now.number)?.open)
      return
    await vaults.giveUp(now.number, now.attempt).catch(() => {})
    // The storage has let it in, or another page has connected it. Whether it is uploaded, the settings say.
    if (vaults.sync(now.number).value) {
      toast(t('syncSetup.isConnected', {
        vault: vaultName(viewOf(now.number)!),
      }))
    }
  }

  // Moving, and new access

  function startMove(number: number, isFollowing = false): void {
    const sync = vaults.sync(number).value
    if (!sync)
      return
    leave()
    const go = () => set({
      ...ofVault(number),
      type: 'move',
      storage: sync.type,
      address: whereText({ ...sync, account: sync.account?.name }),
      isMoving: sync.old !== null,
      isFollowing,
      found: null,
    })
    // An update code has a password of its own, and this page leads to nothing else.
    if (isFollowing)
      go()
    else
      ask(number, go)
  }
  const moving = () => step.value as Extract<SyncStep, { type: 'move' }>

  async function move(number: number, address: string, placeOf: () => Promise<Parameters<Vaults['moveTo']>[1] | NotSignedIn>): Promise<void> {
    await attempt(() => withPermission(address, async () => {
      const place = await placeOf()
      return 'said' in place
        ? place
        : await vaults.moveTo(number, place, owner.typed(number))
    }), {
      done(result) {
        if (!result)
          connectProblem.value = 'denied'
        else if ('said' in result)
          connectProblem.value = result.said
        else if (result.type === 'same')
          connectProblem.value = result.type
        else if (result.type === 'notEmpty')
          connectProblem.value = notEmptyText()
        else if (result.type === 'here')
          connectProblem.value = moveText(result.why)
        else if (vaults.sync(number).value?.old)
          // It is there. Whatever is still to do, the settings say, and each sync goes on.
          showUpdates(number, result.type === 'synced')
        else
          tellConnect(result)
      },
      failed(code) {
        if (!asksAgain(code))
          connectProblem.value = 'failed'
      },
    })
  }
  function tellConnect(result: SyncResult): void {
    const why = failureOf(result)
    // It is connected, and the settings say what it waits for.
    if (why === 'ask' || why === 'stopped')
      return leave()
    connectProblem.value = why ?? 'failed'
  }

  async function changeLogin(login: NewLogin): Promise<void> {
    const { number, storage, address } = moving()
    const read = login.type === 'server'
      ? readAddress(login.address)
      : address
    if (!read) {
      wrongMove.value = 'address'
      return
    }
    await attempt(() => withPermission(read, () => vaults.changeLogin(number, login.type === 'server'
      ? { ...login, address: read }
      : login, owner.typed(number))), {
      done(result) {
        if (!result) {
          problem.value = deniedText()
          return
        }
        const why = failureOf(result)
        if (why && why !== 'ask' && why !== 'stopped')
          problem.value = failureText(why, storage)
        else if (login.type === 's3')
          showUpdates(number, !why)
        else
          leave()
      },
      failed(code) {
        if (!asksAgain(code))
          problem.value = updateText(code)
      },
    })
  }

  async function openUpdate(code: string, password: string): Promise<void> {
    const now = moving()
    await attempt(() => vaults.readUpdate(now.number, toUtf8(code), toUtf8(password)), {
      done: found => set({
        ...now,
        found: { ...found, code, password },
      }),
      failed(code) {
        if (['WrongCredential', 'TypingMistake', 'InvalidValue'].includes(code))
          wrongMove.value = 'code'
        else
          problem.value = updateText(code)
      },
    })
  }
  function backToMove(): void {
    const now = moving()
    giveUp()
    set({ ...now, found: null })
  }
  async function follow(): Promise<void> {
    const { number, found } = moving()
    const { address, account, type, code, password } = found!
    await attempt(() => withPermission(address, async () => {
      const refused = account && await signedIn(account)
      return refused || await vaults.follow(number, toUtf8(code), toUtf8(password))
    }), {
      done(result) {
        if (!result) {
          problem.value = deniedText()
          return
        }
        if ('said' in result) {
          problem.value = result.said
          return
        }
        if (result.type === 'ask')
          return void review(number)
        const why = failureOf(result)
        // The settings say what it waits for.
        if (!why || why === 'ask' || why === 'stopped') {
          leave()
          if (!why) {
            toast(t('syncSetup.followed', {
              vault: vaultName(viewOf(number)!),
            }))
          }
          return
        }
        problem.value = failureText(why, type)
      },
      failed: code => problem.value = updateText(code),
    })
  }

  function showUpdates(number: number, isDone = false): void {
    const sync = vaults.sync(number).value
    if (!sync)
      return
    ask(number, () => set({
      ...ofVault(number),
      type: 'updates',
      storage: sync.type,
      isDone,
      devices: sync.others.map(id => ({
        id,
        name: sync.devices[id] ?? '',
        isWaiting: sync.waiting.includes(id),
      })),
      given: null,
    }))
  }
  async function makeUpdate(device: string | null): Promise<void> {
    const now = step.value as Extract<SyncStep, { type: 'updates' }>
    await attempt(() => vaults.updateCode(now.number, device, owner.typed(now.number)), {
      done(made) {
        if (made.type === 'code') {
          const { code, password, ends } = made
          return set({
            ...now,
            given: { code, password, ends, device },
          })
        }
        problem.value = pairingText(failureOf(made), now.storage)
      },
      failed(code) {
        if (!asksAgain(code))
          problem.value = pairingText(null, now.storage)
      },
    })
  }

  /** The vault whose old place did not answer when the user wanted to leave it. The next click leaves it all the same. */
  let unreadOld: number | null = null
  /** From the settings: what became of it stands there or in a toast. */
  async function leaveOld(number: number, files: boolean): Promise<void> {
    await attempt(() => vaults.leaveOld(number, files, unreadOld === number), {
      done(result) {
        unreadOld = result.type === 'unread'
          ? number
          : null
        if (result.type === 'ask')
          return void review(number)
        toast(leaveText(result.type === 'left'
          ? result
          : result.type === 'waiting' || result.type === 'unread'
            ? result.type
            : notDeleted(result), files))
      },
      failed: code => toast(errorText(code)),
    })
  }

  function startStop(number: number, how: 'here' | 'delete' = 'here'): void {
    const storage = vaults.sync(number).value?.type
    if (!storage)
      return
    leave()
    set({
      ...ofVault(number),
      type: 'stop',
      storage,
      how,
    })
  }
  async function stop(how: 'here' | 'everywhere' | 'delete'): Promise<void> {
    const now = step.value as Extract<SyncStep, { type: 'stop' }>
    const { number, storage } = now
    if (how !== 'here' && !owner.has(number)) {
      return ask(number, () => {
        set({ ...now, how })
        void stop(how)
      })
    }
    await attempt(async () => how === 'here'
      ? await vaults.disconnect(number)
      : await vaults.stopEverywhere(number, how === 'delete', owner.typed(number)), {
      done(result) {
        if (!result || result.type === 'stoppedAll') {
          leave()
          toast(!result
            ? t('syncSetup.stoppedHere')
            : result.left
              ? t('syncSetup.stoppedExcept', { number: result.left })
              : t('syncSetup.stoppedAll'))
          return
        }
        if (result.type === 'ask')
          return void review(number)
        problem.value = stopText(notDeleted(result), storage)
      },
      failed(code) {
        if (asksAgain(code, () => set({ ...now, how })))
          return
        problem.value = {
          title: t('syncSetup.stillOn'),
          text: errorText(code),
        }
      },
    })
  }

  // Devices

  async function showDevices(number: number, removed: RemovedDevicesView | null = null, changed: string[] = []): Promise<void> {
    const storage = vaults.sync(number).value?.type
    if (!storage)
      return leave()
    leave()
    const page = {
      ...ofVault(number),
      type: 'devices' as const,
      storage,
      old: vaults.sync(number).value?.old?.type ?? null,
      removed,
      changed,
    }
    set({ ...page, devices: null })
    await attempt(() => vaults.devices(number), {
      done(result) {
        if (result.type === 'devices')
          return set({ ...page, devices: result.devices })
        if (result.type === 'ask')
          return void review(number)
        problem.value = pairingText(failureOf(result), storage)
      },
      failed: () => problem.value = pairingText(null, storage),
    })
  }
  async function removeDevices(ids: string[]): Promise<void> {
    const now = step.value as Extract<SyncStep, { type: 'devices' }>
    const names = (ids: string[]) => ids.map(id => deviceNameOf(now.devices!, id))
    await attempt(() => vaults.removeDevices(now.number, ids, now.devices!.map(({ id }) => id)), {
      done(result) {
        if (result.type === 'removed') {
          return void showDevices(now.number, {
            names: names(ids),
            changed: names(result.changed),
            unread: names(result.unread),
          }, result.changed)
        }
        if (result.type === 'ask')
          return void review(now.number)
        problem.value = removeText(failureOf(result), now.storage)
      },
      failed: code => problem.value = {
        title: t('sync.notRemoved'),
        text: errorText(code),
      },
    })
  }
  async function trust(number: number, ids: string[]): Promise<void> {
    try {
      const result = await vaults.trust(number, ids)
      if (result.type === 'ask')
        return void review(number)
      const why = failureOf(result)
      toast(why
        ? pairingText(why, vaults.sync(number).value?.type ?? 'server').title
        : t('sync.tookOver'))
      if (!why && step.value?.type === 'devices')
        await showDevices(number)
    }
    catch (error) {
      toast(errorText(codeOf(error)))
    }
  }

  /** In the click. Always with the window: the login that y3p has may be just what is refused. */
  async function signInAgain(number: number): Promise<void> {
    const account = vaults.sync(number).value?.account
    if (!account)
      return
    const result = await withPermission(CLOUD_ADDRESS[account.type], () => signIn(account.type, account)).catch(() => null)
    if (result && 'why' in result) {
      toast(t('sync.titleAndText', signInText(result.why, account.type, account.name)))
    }
    // Also after an error: the sync says what is wrong.
    else {
      await vaults.syncNow(number).catch(() => {})
    }
  }
  /** Right after unlocking. Otherwise the line says that sync is paused. */
  async function renewLogin(number: number): Promise<void> {
    const account = vaults.sync(number).value?.account
    // One that can only be read does not sync.
    if (account && !viewOf(number)?.readOnly && await renewBriefly(account).catch(() => false))
      await vaults.syncNow(number).catch(() => {})
  }
  /** In the click */
  async function allow(number: number): Promise<void> {
    if (await platform.permissions.ask(vaults.sync(number).value!.address))
      await vaults.syncNow(number).catch(() => {})
  }

  // Another device

  function addDevice(number: number): void {
    ask(number, () => void makePairing(number))
  }
  async function makePairing(number: number): Promise<void> {
    const storage = vaults.sync(number).value?.type
    if (!storage)
      return leave()
    const page = {
      ...ofVault(number),
      type: 'addDevice' as const,
      storage,
    }
    set({ ...page, pairing: null })
    await attempt(() => vaults.pairing(number, owner.typed(number)), {
      done(made) {
        if (made.type === 'code') {
          const { code, password, ends } = made
          return set({
            ...page,
            pairing: { code, password, ends },
          })
        }
        problem.value = pairingText(failureOf(made), storage)
      },
      failed(code) {
        if (!asksAgain(code, () => void makePairing(number)))
          problem.value = pairingText(null, storage)
      },
    })
  }
  function madeCode(): string {
    const now = step.value as Extract<SyncStep, { type: 'addDevice' | 'updates' }>
    return (now.type === 'updates'
      ? now.given!
      : now.pairing!).code
  }
  async function copyCode(): Promise<void> {
    toast(await copy(madeCode())
      ? t('syncSetup.copied')
      : t('syncSetup.notCopied'))
  }
  function saveCode(): void {
    // Without the name of the vault: the file goes through other hands.
    download(new Blob([
      madeCode(),
    ], { type: 'text/plain' }), `${t('syncSetup.codeFile')}.txt`)
  }

  // Joining

  function startJoin(): void {
    leave()
    set({
      type: 'join',
      device: deviceName(),
      joining: null,
      isStrict: false,
      code: '',
      round: 0,
    })
  }

  /** The code is forgotten, so what was typed goes too. */
  function expire(joining: PreparedJoin): void {
    const now = step.value
    if (now?.type !== 'join' || now.joining !== joining)
      return
    set({
      ...now,
      joining: null,
      isStrict: false,
      code: '',
      round: now.round + 1,
    })
    problem.value = joinText('NotOpen', null)
  }

  /** The file of `saveCode`, read as text and never shown */
  async function takeFile(file: File): Promise<void> {
    if (step.value?.type !== 'join')
      return
    const text = file.size <= 100_000
      ? (await file.text().catch(() => '')).trim()
      : ''
    if (step.value?.type !== 'join')
      return
    if (text.startsWith('y3p-pair:')) {
      step.value = { ...step.value, code: text }
    }
    else {
      problem.value = {
        title: t('syncSetup.noPairingTitle'),
        text: t('syncSetup.noPairing'),
      }
    }
  }

  async function find(choice: JoinChoice): Promise<void> {
    const now = step.value as Extract<SyncStep, { type: 'join' }>
    /** Only the service, until somebody is signed in */
    let from: JoinFrom | CloudType
    if (choice.type === 'pairing') {
      from = {
        type: 'pairing',
        code: toUtf8(choice.code),
        password: toUtf8(choice.password),
      }
    }
    else if (choice.type === 'server') {
      const address = readAddress(choice.address)
      if (!address) {
        wrongJoin.value = 'address'
        return
      }
      from = { ...choice, address }
    }
    else if (choice.type === 'googleDrive' || choice.type === 'oneDrive') {
      from = choice.type
    }
    else {
      const settings = trimmed(choice.settings)
      wrongJoin.value = wrongSetting(settings)
      if (wrongJoin.value)
        return
      from = { type: 's3', settings }
    }
    await attempt(async () => {
      if (typeof from !== 'string')
        return await vaults.prepareJoin(from)
      const cloud = await withPermission(CLOUD_ADDRESS[from], () => newCloud(from))
      return !cloud || 'said' in cloud
        ? cloud
        : await vaults.prepareJoin(cloud)
    }, {
      done(joining) {
        if (!joining || 'said' in joining) {
          problem.value = joining?.said ?? deniedText()
          return
        }
        if (joining.here !== null) {
          joining.cancel()
          return isHere(joining.here)
        }
        set({ ...now, joining, isStrict: false })
        // After some minutes, or when the computer is locked, the code is forgotten.
        joining.signal.addEventListener('abort', () => expire(joining))
      },
      failed(code) {
        if (choice.type === 'pairing' && ['WrongCredential', 'TypingMistake', 'InvalidValue'].includes(code)) {
          wrongJoin.value = 'pairing'
        }
        else if (choice.type === 'pairing' && ['Damaged', 'UnknownFormat'].includes(code)) {
          problem.value = {
            title: t('syncSetup.notWholePairingTitle'),
            text: t('syncSetup.notWholePairing'),
          }
        }
        else {
          problem.value = joinText(code, null)
        }
      },
      late: joining => joining && 'cancel' in joining && joining.cancel(),
    })
  }

  function isHere(number: number): void {
    leave()
    show(number)
    toast(t('syncSetup.isHere'))
  }

  async function join({ password, kit }: { password: string | null, kit: string | null }, device: string): Promise<void> {
    const now = step.value as Extract<SyncStep, { type: 'join' }>
    const joining = now.joining!
    const by = kit === null
      ? 'password'
      : password === null
        ? 'kit'
        : 'strict'
    await attempt(() => withPermission(joining.address, async () => {
      const refused = joining.account && await signedIn(joining.account)
      return refused || await joining.join(kit === null
        ? {
            password: toUtf8(password!),
          }
        : {
            kit: toUtf8(kit),
            ...password !== null && {
              password: toUtf8(password),
            },
          }, device)
    }), {
      done(result) {
        if (result && 'said' in result) {
          problem.value = result.said
          return
        }
        switch (result?.type) {
          case undefined:
            problem.value = deniedText()
            break
          case 'joined':
            leave()
            show(result.number)
            toast(t('syncSetup.joined'))
            if (result.reports.some(({ type }) => type === 'slotsNotExpected'))
              toast(t('syncSetup.keysChanged'))
            break
          case 'here':
            isHere(result.number)
            break
          case 'unread':
            problem.value = {
              title: t('syncSetup.unreadTitle'),
              text: t('syncSetup.unread'),
            }
            break
          case 'failed':
            problem.value = failureText(result.why, joining.storage)
            break
          default:
            problem.value = joinText('Unknown', by)
        }
      },
      failed(code) {
        // A strict kit without its password
        if (code === 'InvalidValue' && kit !== null && password === null) {
          step.value = { ...now, isStrict: true }
          return
        }
        if (joining.signal.aborted)
          return expire(joining)
        problem.value = joinText(code, by)
      },
      late(result) {
        if (result && 'type' in result && result.type === 'joined')
          toast(t('syncSetup.joined'))
      },
    })
  }

  /** Another code or other settings */
  function backToFind(): void {
    platform.signIn.cancel?.()
    const now = step.value as Extract<SyncStep, { type: 'join' }>
    giveUp()
    set({
      ...now,
      joining: null,
      isStrict: false,
      code: '',
    })
  }

  // What sync asks

  async function review(number: number): Promise<void> {
    leave()
    let end: (() => void) | null = null
    await attempt(async () => {
      end = await takeQuestion(number)
      // What the last sync asked can be answered or over by now.
      return end && await vaults.syncNow(number, [])
    }, {
      done(result) {
        if (result?.type === 'ask') {
          endQuestion = end
          return showGoing(number, result)
        }
        end?.()
        if (!result)
          toast(t('sync.askedElsewhere'))
      },
      failed(code) {
        end?.()
        toast(errorText(code))
      },
      late: () => end?.(),
      lost: () => end?.(),
    })
  }
  function showGoing(number: number, { entries, tooLarge }: Extract<SyncResult, { type: 'ask' }>, given: GivenAnswer[] = []): void {
    if (!viewOf(number)?.open)
      return leave()
    const removals = new Map(entries.map(({ id, removal }) => [
      id.toHex(),
      removal,
    ]))
    const all = new Map(vaults.entries(number).value.map(entry => [entry.id, entry]))
    const going = [...removals].flatMap(([id, how]) => {
      const entry: EntryView | undefined = all.get(id)
      return entry
        ? [
            { entry, how },
          ]
        : []
    })
    set({
      ...ofVault(number),
      type: 'going',
      going,
      removals,
      given,
      tooLarge,
    })
  }
  async function answerGoing(keep: string[]): Promise<void> {
    const { number, removals, going, given: before } = step.value as Extract<SyncStep, { type: 'going' }>
    const shown = new Set(going.map(({ entry }) => entry.id))
    const given: GivenAnswer[] = [
      ...before,
      ...[...removals].map(([id, removal]) => ({
        id,
        removal,
        // What could not be shown was not decided.
        answer: keep.includes(id) || !shown.has(id)
          ? 'keep' as const
          : 'accept' as const,
      })),
    ]
    await attempt(() => vaults.syncNow(number, given), {
      done(result) {
        if (result.type === 'ask')
          return showGoing(number, result, given)
        // Somebody went to another tab at once. The answers count only after a whole round.
        const why = result.type === 'ended'
          ? 'busy'
          : failureOf(result)
        if (why && why !== 'stopped')
          problem.value = failureText(why as SyncFailure, vaults.sync(number).value?.type ?? 'server')
        else
          leave()
      },
      failed: code => problem.value = {
        title: '',
        text: errorText(code),
      },
    })
  }

  // Another password or kit

  function askAccess(number: number): void {
    const what = viewOf(number)?.newAccess
    if (!what)
      return
    leave()
    set({
      ...ofVault(number),
      type: 'access',
      what,
    })
  }
  /** `null`: the user has read that there is no kit any more. */
  async function confirmAccess(typed: string | null, password: string | null = null): Promise<void> {
    const { number, what } = step.value as Extract<SyncStep, { type: 'access' }>
    await attempt(async () => {
      if (typed !== null && what === 'password') {
        // Slower after each wrong one, for whoever guesses at an open vault
        const answer = await vaults.checkPassword(number, toUtf8(typed))
        if (answer.type !== 'right')
          return answer
      }
      return await vaults.run(number, 'confirmAccess', typed === null
        ? null
        : what === 'kit'
          ? {
              kit: toUtf8(typed),
              ...password !== null && {
                password: toUtf8(password),
              },
            }
          : {
              password: toUtf8(typed),
            })
    }, {
      done(deleted) {
        if (deleted && typeof deleted === 'object') {
          problem.value = {
            title: '',
            text: deleted.wait
              ? triesText(deleted)
              : accessText('WrongCredential', what, false),
          }
          return
        }
        leave()
        toast(deleted
          ? t('sync.confirmedDeleted', { number: deleted })
          : t('sync.confirmed'))
        // The other one, if both changed
        askAccess(number)
      },
      failed: code => problem.value = {
        title: code === 'NeedsNewerVersion'
          ? t('sync.update')
          : '',
        text: accessText(code, what, password !== null),
      },
    })
  }
  function another(): void {
    const { number, what } = step.value as Extract<SyncStep, { type: 'access' }>
    leave()
    if (what === 'kit')
      makeKit(number)
    else
      setPassword(number)
  }

  return {
    step,
    working,
    problem,
    connectProblem,
    wrongJoin,
    wrongMove,
    leave,
    checkOwner,
    startMove,
    changeLogin,
    openUpdate,
    backToMove,
    follow,
    showUpdates,
    makeUpdate,
    leaveOld,
    startConnect,
    connect,
    cancelConnect,
    startStop,
    stop,
    showDevices,
    removeDevices,
    trust,
    allow,
    addDevice,
    copyCode,
    saveCode,
    signInAgain,
    renewLogin,
    startJoin,
    takeFile,
    find,
    join,
    backToFind,
    review,
    answerGoing,
    askAccess,
    confirmAccess,
    another,
    /** Open vaults on a server, for another one */
    onServer: (number: number) => vaults.views.value.flatMap((view) => {
      const sync = view.number !== number && view.open
        ? vaults.sync(view.number).value
        : null
      return sync?.type === 'server'
        ? [
            {
              number: view.number,
              name: vaultName(view),
              address: sync.address,
            },
          ]
        : []
    }),
  }
}

export type Sync = ReturnType<typeof useSync>

function accessText(code: VaultErrorCode, what: 'password' | 'kit', isStrict: boolean): string {
  if (code === 'WrongCredential') {
    if (isStrict)
      return t('sync.strictWrong')
    return what === 'kit'
      ? t('sync.kitWrong')
      : t('sync.passwordWrong')
  }
  // The kit alone never asks for the password.
  if (code === 'NeedsNewerVersion') {
    return what === 'kit'
      ? t('errors.newerPasswordStrict')
      : t('sync.passwordNewer')
  }
  return code === 'TypingMistake'
    ? t('errors.typingMistake')
    : errorText(code)
}

/** Pasted text often ends with a space. */
function trimmed(settings: S3Values): S3Values {
  return Object.fromEntries(Object.entries(settings).map(([key, value]) => [
    key,
    typeof value === 'string'
      ? value.trim()
      : value,
  ])) as unknown as S3Values
}
