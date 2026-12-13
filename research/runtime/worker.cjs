// Fixed trusted benchmark requests over length-prefixed stdin. No access to terminal data.
const fs = require('node:fs')
const [mode, code] = process.argv.slice(1)
const wasm = mode === 'jit' ?
  new WebAssembly.Instance(new WebAssembly.Module(Buffer.from(code, 'hex'))).exports : null
const header = Buffer.alloc(4)
const buf = Buffer.alloc(65536)
const prefix = Buffer.from('https://')
function read(buffer) {
  let pos = 0
  while (pos < buffer.length) {
    const n = fs.readSync(0, buffer, pos, buffer.length - pos)
    if (!n) process.exit(0)
    pos += n
  }
  return buffer
}
while (true) {
  const raw = read(buf.subarray(0, read(header).readUInt32LE()))
  const bytes = mode === 'js-json' ? Buffer.from(JSON.parse(raw.toString())) : raw
  let sum = 0
  if (wasm) {
    new Uint8Array(wasm.memory.buffer).set(bytes)
    sum = wasm.scan(bytes.length)
  } else {
    let i = 0
    while ((i = bytes.indexOf(prefix, i)) !== -1) {
      sum += i + 1
      i += 8
    }
  }
  header.writeUInt32LE(sum)
  fs.writeSync(1, header)
}
