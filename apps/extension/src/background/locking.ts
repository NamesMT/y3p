import type { Announced } from '@local/app/vault/protocol'
import { numberOf, readTimes } from '@local/app/session/keys'
import { hasSlept, lockEverywhere, lockWithComputer } from '@local/app/session/locking'

/** Locks vaults when their time is over, when the screen locks, and after the computer was asleep. */
export function watchLocks(): void {
  const channel = new BroadcastChannel('y3p')
  const withComputer = () => {
    channel.postMessage({ computer: 'locked' } satisfies Announced)
    return lockWithComputer(number => lockEverywhere(channel, number))
  }

  chrome.idle.onStateChanged.addListener((state) => {
    if (state === 'locked')
      void withComputer()
  })

  chrome.alarms.onAlarm.addListener(({ name }) => {
    if (name === 'lock')
      void removeDue(channel).then(plan)
    else if (name === 'beat')
      void beat(withComputer).then(plan)
  })

  chrome.storage.session.onChanged.addListener((changes) => {
    if (Object.keys(changes).some(name => numberOf(name) !== null))
      void plan()
  })
}

async function removeDue(channel: BroadcastChannel): Promise<void> {
  const due = (await readTimes()).filter(({ until }) => until <= Date.now())
  await chrome.storage.session.remove(due.map(({ name }) => name))
  // Also a page of "Every time" compares then, and one that is frozen.
  channel.postMessage({ check: true } satisfies Announced)
}

async function beat(withComputer: () => Promise<void>): Promise<void> {
  if (await hasSlept())
    await withComputer()
  await chrome.storage.session.set({
    beat: Date.now(),
  })
}

let planned: Promise<void> = Promise.resolve()

/** One after the other, so that the last one has seen everything. */
function plan(): Promise<void> {
  return planned = planned.then(setAlarms).catch(() => {})
}

/** One alarm for the earliest time, and one each minute, while a vault is open. */
async function setAlarms(): Promise<void> {
  const times = (await readTimes()).map(({ until }) => until)
  if (!times.length) {
    await Promise.all(['lock', 'beat'].map(name => chrome.alarms.clear(name)))
    return
  }
  await chrome.alarms.create('lock', {
    when: Math.min(...times),
  })
  if (!await chrome.alarms.get('beat'))
    await chrome.alarms.create('beat', { periodInMinutes: 1 })
}
