import type { ChildProcess } from 'node:child_process'
import { execFile, spawn } from 'node:child_process'
import { createHash, randomBytes, randomInt } from 'node:crypto'
import { existsSync } from 'node:fs'
import { chmod, mkdir, mkdtemp, readFile, rename, rm, writeFile } from 'node:fs/promises'
import { createServer } from 'node:net'
import { tmpdir } from 'node:os'
import path from 'node:path'
import process from 'node:process'
import { promisify } from 'node:util'

// Real S3-compatible services, each with one empty bucket. Their programs are downloaded once into `target/tools`,
// and are only used if they are exactly these.

const run = promisify(execFile)
const TOOLS = path.join(import.meta.dirname, '../../../target/tools')

interface Program {
  folder: string
  name: string
  url: string
  /** Of the program itself, also if it comes in an archive. */
  sha256: string
}

// Linux on x86-64 only, as in CI.
const programs = {
  garage: {
    folder: 'garage-2.6.0',
    name: 'garage',
    url: 'https://garagehq.deuxfleurs.fr/_releases/v2.6.0/x86_64-unknown-linux-musl/garage',
    sha256: 'c270bd65431ca32f0b0d5df23bab71e3b64a08517fdf9037968f146ed17c51c7',
  },
  seaweedfs: {
    folder: 'seaweedfs-4.59',
    name: 'weed',
    url: 'https://github.com/seaweedfs/seaweedfs/releases/download/4.59/linux_amd64.tar.gz',
    sha256: '9ba1eab118374fed1fd39ba864c4bad315f8496c9ff562b359248d35f004b662',
  },
} satisfies Record<string, Program>

export type ServiceName = keyof typeof programs
export const services = Object.keys(programs) as ServiceName[]

/** The settings under which the extension reaches it, but for the folder. */
export interface Service {
  address: string
  region: string
  bucket: string
  keyId: string
  secret: string
  pathStyle: true
  stop: () => Promise<void>
}

async function programOf(service: ServiceName): Promise<string> {
  const { folder, name, url, sha256 } = programs[service]
  const file = path.join(TOOLS, folder, name)
  if (!existsSync(file)) {
    const response = await fetch(url)
    if (!response.ok)
      throw new Error(`${url}: ${response.status}`)
    await mkdir(TOOLS, { recursive: true })
    const loading = await mkdtemp(path.join(TOOLS, 'loading-'))
    const bytes = new Uint8Array(await response.arrayBuffer())
    if (url.endsWith('.tar.gz')) {
      await writeFile(path.join(loading, 'archive'), bytes)
      await run('tar', ['-xzf', 'archive', name], { cwd: loading })
      await rm(path.join(loading, 'archive'))
    }
    else {
      await writeFile(path.join(loading, name), bytes)
    }
    await chmod(path.join(loading, name), 0o755)
    // Another run can have been faster.
    await rename(loading, path.join(TOOLS, folder)).catch(() => rm(loading, { recursive: true }))
  }
  const found = createHash('sha256').update(await readFile(file)).digest('hex')
  if (found !== sha256)
    throw new Error(`${file} has another SHA-256: ${found}`)
  return file
}

const isOpen = async (url: string): Promise<boolean> => (await fetch(url)).status < 500

export interface OwnServer {
  address: string
  /** For a new person. */
  invite: () => Promise<string>
  /** Ends it as a crash would. `start` begins again with the same data, at the same address. */
  kill: () => Promise<void>
  start: () => Promise<void>
  /** Deletes the data too. */
  stop: () => Promise<void>
}

/** Our own server, built from `crates/y3p-server`. `limits`: other ones than usual, by their names. */
export async function startServer(limits: Record<string, number> = {}): Promise<OwnServer> {
  const root = path.join(import.meta.dirname, '../../..')
  await run('cargo', [
    'build',
    '--quiet',
    '--locked',
    '-p',
    'y3p-server',
  ], { cwd: root })
  const { stdout } = await run('cargo', [
    'metadata',
    '--format-version=1',
    '--no-deps',
    '--locked',
  ], { cwd: root, maxBuffer: 2 ** 26 })
  const program = path.join((JSON.parse(stdout) as { target_directory: string }).target_directory, 'debug/y3p-server')
  const folder = await mkdtemp(path.join(tmpdir(), 'y3p-server-'))
  const port = await freePort()
  const address = `http://127.0.0.1:${port}`
  let child: ChildProcess | undefined
  const server: OwnServer = {
    address,
    async start() {
      const started = spawn(program, [
        'serve',
        '--data',
        folder,
        '--listen',
        `127.0.0.1:${port}`,
      ], { stdio: 'ignore' })
      child = started
      const end = Date.now() + 20_000
      while (!await isOpen(`${address}/v1/info`).catch(() => false)) {
        if (started.exitCode !== null || Date.now() > end)
          throw new Error('Our server did not start')
        await new Promise(resolve => setTimeout(resolve, 50))
      }
    },
    async kill() {
      if (child && child.exitCode === null && child.signalCode === null) {
        const ended = new Promise(resolve => child!.once('exit', resolve))
        child.kill('SIGKILL')
        await ended
      }
    },
    invite: async () => (await run(program, ['invite', '--data', folder])).stdout.trim(),
    async stop() {
      await server.kill()
      await rm(folder, { recursive: true, force: true, maxRetries: 5 })
    },
  }
  await server.start()
  for (const [name, limit] of Object.entries(limits)) {
    await run(program, [
      'limit',
      name,
      String(limit),
      '--data',
      folder,
    ])
  }
  // They count from the next start.
  if (Object.keys(limits).length) {
    await server.kill()
    await server.start()
  }
  return server
}

/** Below those that the system gives to others, who could take it before the service starts again. */
async function freePort(tries = 20): Promise<number> {
  const port = randomInt(10_000, 32_000)
  const server = createServer()
  try {
    await new Promise<void>((resolve, reject) => {
      server.once('error', reject)
      server.listen(port, '127.0.0.1', resolve)
    })
  }
  catch (error) {
    if (!tries)
      throw error
    return await freePort(tries - 1)
  }
  await new Promise(resolve => server.close(resolve))
  return port
}

async function freePorts(count: number): Promise<number[]> {
  const ports = new Set<number>()
  while (ports.size < count)
    ports.add(await freePort())
  return [...ports]
}

/** Starts a service and waits until `isReady` gives `true`. */
export async function start(service: ServiceName): Promise<Service> {
  const program = await programOf(service)
  const folder = await mkdtemp(path.join(tmpdir(), `y3p-${service}-`))
  const keyId = `GK${randomBytes(12).toString('hex')}`
  const secret = randomBytes(32).toString('hex')
  const bucket = 'vaults'
  const { child, address, region, isReady } = service === 'garage'
    ? await garage(program, folder, { keyId, secret, bucket })
    : await seaweedfs(program, folder, { keyId, secret, bucket })
  let output = ''
  child.stdout!.on('data', text => output += text)
  child.stderr!.on('data', text => output += text)
  const stop = async (): Promise<void> => {
    if (child.exitCode === null && child.signalCode === null) {
      const ended = new Promise(resolve => child.once('exit', resolve))
      child.kill('SIGKILL')
      await ended
    }
    await rm(folder, { recursive: true, force: true, maxRetries: 5 })
  }
  const end = Date.now() + 60_000
  while (!await isReady().catch(() => false)) {
    if (child.exitCode !== null || Date.now() > end) {
      await stop()
      throw new Error(`${service} did not start:\n${output.slice(-4000)}`)
    }
    await new Promise(resolve => setTimeout(resolve, 200))
  }
  return {
    address,
    region,
    bucket,
    keyId,
    secret,
    pathStyle: true,
    stop,
  }
}

interface Login {
  keyId: string
  secret: string
  bucket: string
}
interface Started {
  child: ChildProcess
  address: string
  region: string
  isReady: () => Promise<boolean>
}

async function garage(program: string, folder: string, { keyId, secret, bucket }: Login): Promise<Started> {
  const [api, rpc] = await freePorts(2)
  const config = path.join(folder, 'garage.toml')
  await writeFile(config, `
metadata_dir = "${folder}/meta"
data_dir = "${folder}/data"
db_engine = "sqlite"
replication_factor = 1
rpc_bind_addr = "127.0.0.1:${rpc}"
rpc_public_addr = "127.0.0.1:${rpc}"
rpc_secret = "${randomBytes(32).toString('hex')}"
[s3_api]
s3_region = "garage"
api_bind_addr = "127.0.0.1:${api}"
`)
  const env = {
    GARAGE_DEFAULT_ACCESS_KEY: keyId,
    GARAGE_DEFAULT_SECRET_KEY: secret,
    GARAGE_DEFAULT_BUCKET: bucket,
  }
  const address = `http://127.0.0.1:${api}`
  return {
    child: spawn(program, [
      '-c',
      config,
      'server',
      '--single-node',
      '--default-bucket',
    ], { env }),
    address,
    region: 'garage',
    isReady: async () => await isOpen(address)
      && (await run(program, ['-c', config, 'bucket', 'list'])).stdout.includes(bucket),
  }
}

async function seaweedfs(program: string, folder: string, { keyId, secret, bucket }: Login): Promise<Started> {
  const names = [
    'master.port',
    'volume.port',
    'filer.port',
    's3.port',
  ]
  const all = await freePorts(names.length * 2)
  // Otherwise a port for gRPC is 10,000 above the first one, which can be too high.
  const ports = names.flatMap((name, at) => [`-${name}=${all[at * 2]}`, `-${name}.grpc=${all[at * 2 + 1]}`])
  const config = path.join(folder, 's3.json')
  await writeFile(config, JSON.stringify({
    identities: [
      {
        name: 'y3p',
        credentials: [
          { accessKey: keyId, secretKey: secret },
        ],
        actions: ['Admin', 'Read', 'Write', 'List'].map(action => action === 'Admin'
          ? action
          : `${action}:${bucket}`),
      },
    ],
  }))
  const address = `http://127.0.0.1:${all[6]}`
  const master = `127.0.0.1:${all[0]}.${all[1]}`
  // It writes its logs there.
  const env = { ...process.env, TMPDIR: folder }
  let isMade = false
  return {
    child: spawn(program, [
      'server',
      `-dir=${folder}`,
      '-ip=127.0.0.1',
      '-ip.bind=127.0.0.1',
      '-filer',
      '-s3',
      `-s3.config=${config}`,
      '-volume.max=5',
      '-master.volumeSizeLimitMB=64',
      ...ports,
    ], { env }),
    address,
    region: 'us-east-1',
    async isReady() {
      if (!await isOpen(address))
        return false
      if (!isMade) {
        const shell = spawn(program, ['shell', `-master=${master}`, `-filer=127.0.0.1:${all[4]}.${all[5]}`], { env })
        shell.stdin.end(`s3.bucket.create -name ${bucket}\ns3.bucket.list\n`)
        let output = ''
        shell.stdout.on('data', text => output += text)
        await new Promise(resolve => shell.once('exit', resolve))
        isMade = output.includes(`  ${bucket}\t`) || output.includes(`create bucket under`)
      }
      return isMade
    },
  }
}
