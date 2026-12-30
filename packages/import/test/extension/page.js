/** Calls one reader in a worker of its own, as a client does. */
async function read(method, values, module) {
  const worker = new Worker('worker.js', { type: 'module' })
  try {
    const answer = new Promise((resolve, reject) => {
      worker.onmessage = ({ data }) => resolve(data)
      worker.onerror = reject
    })
    worker.postMessage({ module, method, values })
    return await answer
  }
  finally {
    worker.terminate()
  }
}

const text = ({ result, error }) => error ?? result.map(code => new TextDecoder().decode(code))

// The test calls these.

globalThis.readCanvas = async ({ rgba, width, height }) => {
  const canvas = new OffscreenCanvas(width, height)
  const context = canvas.getContext('2d')
  context.putImageData(new ImageData(new Uint8ClampedArray(rgba), width, height), 0, 0)
  const { data } = context.getImageData(0, 0, width, height)
  return text(await read('readPicture', [data, width, height, 'page']))
}

globalThis.readCamera = async ({ rgba, width, height }) => {
  // A frame as cameras give it: brightness, and then the colours of 2 x 2 pixels.
  const planes = new Uint8Array(width * height * 3 / 2).fill(128)
  planes.set(rgba.filter((_, at) => at % 4 === 0))
  const frame = new VideoFrame(planes, {
    format: 'I420',
    codedWidth: width,
    codedHeight: height,
    timestamp: 0,
  })
  const bytes = new Uint8Array(frame.allocationSize())
  const [{ offset, stride }] = await frame.copyTo(bytes)
  frame.close()
  return text(await read('readFrame', [
    bytes.subarray(offset),
    width,
    height,
    stride,
  ]))
}

globalThis.readBackup = async (file, password) => {
  const module = await WebAssembly.compileStreaming(fetch('pkg/import_bg.wasm'))
  const values = [
    Uint8Array.from(file),
    new TextEncoder().encode(password),
  ]
  const { result, error } = await read('readFile', values, module)
  return error ?? result.entries.length
}
