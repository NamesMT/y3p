import type { Buffer } from 'node:buffer'
import type { AddressInfo } from 'node:net'
import { once } from 'node:events'
import { createServer } from 'node:http'
import { registerHooks } from 'node:module'
import process from 'node:process'
import { buffer } from 'node:stream/consumers'

// The small S3, Google Drive and OneDrive as a program, for the tests of `crates/y3p-sync`. It prints their
// addresses, and ends with its input.

// Our files leave out the ending of those that they import. Node wants it.
registerHooks({
  resolve: (name, context, next) => next(name.startsWith('.')
    ? `${name}.ts`
    : name, context),
})

async function run() {
  const { FakeDrive } = await import('./fake-drive')
  const { FakeOneDrive } = await import('./fake-onedrive')
  const { FakeS3 } = await import('./fake-s3')
  const s3 = await FakeS3.start()
  const clouds = [await FakeDrive.start(), await FakeOneDrive.start()] as const

  const change = (method: string, name: string, body: Buffer): unknown => {
    if (method === 'GET') {
      return [
        ...s3.objects.keys(),
      ].filter(key => key.startsWith(name))
    }
    if (method === 'DELETE')
      return s3.objects.delete(name)
    // Fields of the S3, or the logins that are valid at the others.
    const { tokens, ...fields } = JSON.parse(body.toString()) as { tokens?: string[] }
    Object.assign(s3, fields)
    for (const cloud of tokens
      ? clouds
      : []) {
      cloud.tokens.clear()
      tokens!.forEach(token => cloud.tokens.add(token))
    }
    return null
  }
  const control = createServer((request, response) => {
    void buffer(request).then((body) => {
      const name = decodeURIComponent(request.url!.slice(1))
      response.end(JSON.stringify(change(request.method!, name, body)))
    })
  }).listen(0, '127.0.0.1')
  await once(control, 'listening')
  process.stdin.resume().on('end', () => process.exit())
  process.stdout.write(`${JSON.stringify({
    s3: s3.address,
    drive: clouds[0].address,
    oneDrive: clouds[1].address,
    control: `http://127.0.0.1:${(control.address() as AddressInfo).port}`,
  })}\n`)
}

void run()
