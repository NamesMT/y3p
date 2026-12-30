import { writeFileSync } from 'node:fs'
import path from 'node:path'
import process from 'node:process'
import { hasSmallDisks, takeViolations } from '@local/browser-tests'
import { expect, it } from 'vitest'
import { text } from '../daily-help'
import { Dice } from './dice'
import { Settled, User } from './user'
import { World } from './world'

// The long random run: `pnpm -F @local/extension test:long [minutes] [users] [seed]`. Each user has a computer and a
// process of its own. A seed repeats the steps, but not the moments: how far a save had come when the browser was killed
// differs from run to run. After a failure, the last steps are in the message.

const minutes = Number(process.env.LONG_MINUTES ?? 1)
const seed = Number(process.env.LONG_SEED ?? Date.now() % 1e6)

/** Each step with how often it comes. */
const STEPS: [keyof User & string, number][] = [
  ['add', 14],
  ['edit', 16],
  ['editTwice', 4],
  ['saveTogether', 4],
  ['trash', 7],
  ['restore', 4],
  ['erase', 4],
  ['clearVersions', 5],
  ['move', 5],
  ['import', 4],
  ['leaveForm', 6],
  ['goOn', 6],
  ['read', 5],
  ['lock', 5],
  ['chooseTime', 2],
  ['unlockWithKit', 3],
  ['changePassword', 4],
  ['changeKit', 3],
  ['export', 4],
  ['restoreBackup', 4],
  ['compareEarlier', 4],
  ['settle', 8],
  ['create', 3],
  ['copyAll', 1],
  ['remove', 4],
  ['putBack', 3],
  ['deleteForGood', 5],
  ['closePage', 3],
  ['restart', 14],
  ['loseRow', 3],
  ['fullDisk', 3],
]

it(`a random user with the seed ${seed}`, async () => {
  const dice = new Dice(seed)
  const world = new World(dice, dice.pick(['157', 'current']), dice.pick(['SQLite', 'LevelDB']))
  const user = new User(world)
  const steps = STEPS.filter(([name]) => name !== 'fullDisk' || hasSmallDisks())
  const all = steps.reduce((sum, [, weight]) => sum + weight, 0)
  const start = Date.now()
  let count = 0
  const report = () => [
    `Seed ${seed}, Chrome ${world.chrome}, ${world.kind}: ${count} steps in ${Math.round((Date.now() - start) / 1000)} s`,
    `Steps: ${JSON.stringify(Object.fromEntries([...user.done].sort()))}`,
    `Cut off: ${JSON.stringify(Object.fromEntries(user.cuts))}`,
    `Limits: ${JSON.stringify(Object.fromEntries(world.model.limits))}`,
    `Searched ${Math.round(world.searched / 1024 ** 2)} MiB of files`,
  ].join('\n')

  console.warn(`Seed ${seed}, Chrome ${world.chrome}, ${world.kind}`)
  try {
    await user.begin()
    await user.create()
    const wrong = await world.check()
    if (wrong.length)
      throw new Error(wrong.join('\n'))
    while (Date.now() - start < minutes * 60_000) {
      let at = dice.below(all)
      const name = steps.find(([, weight]) => (at -= weight) < 0)![0]
      user.log.push(`${count + 1}. ${name}`)
      const began = Date.now()
      const done = await (user[name] as () => Promise<string | null>)().catch((error) => {
        if (error instanceof Settled)
          return 'settle a damage'
        throw error
      })
      if (done === null) {
        user.log.pop()
        continue
      }
      count++
      const ended = Date.now()
      user.done.set(done, (user.done.get(done) ?? 0) + 1)
      const wrong = [
        ...user.wrong.splice(0),
        ...await world.check(),
      ]
      user.log.push(`  took ${ended - began} ms, and the look after it ${Date.now() - ended}`)
      if (wrong.length)
        throw new Error(wrong.join('\n'))
    }
    console.warn(report())
  }
  catch (error) {
    const screens = await Promise.all(world.pages.map(page => page
      ? text(page, 'body').catch(() => 'gone')
      : 'closed'))
    throw new Error([
      (error as Error).message,
      `\nThe last steps:\n${user.log.slice(-25).join('\n')}`,
      `\nThe pages:\n${screens.map(text => text.slice(0, 700)).join('\n')}`,
      `\n${report()}`,
    ].join('\n'), { cause: error })
  }
  finally {
    if (process.env.LONG_LOG)
      writeFileSync(path.join(process.env.LONG_LOG, `${seed}.log`), user.log.join('\n'))
    await world.end()
    await takeViolations()
  }
  expect(count).toBeGreaterThan(0)
}, (minutes + 4) * 60_000)
