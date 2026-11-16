import init, {
  SharedF32,
  Vector3,
  engine_ready,
  lerp,
  scale_array,
} from '../../wasm/rust-engine/pkg/rust_engine.js'

export type TransferDemo = {
  lerp: number
  scaled: number[]
  vectorLength: number
  vectorSum: [number, number, number]
  sharedSum: number
  sharedAfterFill: number[]
}

/** A live view of a `SharedF32` inside the Wasm memory. Recreate it if `memory.buffer` changes. */
export function sharedF32View(
  memory: WebAssembly.Memory,
  buffer: SharedF32,
): Float32Array {
  return new Float32Array(memory.buffer, buffer.ptr(), buffer.len())
}

export async function runTransferDemo(): Promise<TransferDemo> {
  const wasm = await init()
  if (!engine_ready()) {
    throw new Error('wasm engine is not ready')
  }

  // 1. f32 goes across as a number.
  const lerpValue = lerp(0, 10, 0.25)

  // 2. Float32Array is copied in and a new Float32Array is copied out.
  const scaled = Array.from(scale_array(new Float32Array([1, 2, 3]), 2))

  // 3. Vector3 is a Rust object. `add` returns another object; both need `free()`.
  const left = new Vector3(3, 4, 0)
  const right = new Vector3(1, 2, 3)
  const offset = new Vector3(4, 5, 6)
  const added = right.add(offset)
  const vectorLength = left.length()
  const vectorSum: [number, number, number] = [added.x, added.y, added.z]
  added.free()
  offset.free()
  right.free()
  left.free()

  // 4. Shared memory: JS writes the bytes, Rust reads the same bytes, then the reverse.
  const shared = new SharedF32(4)
  const view = sharedF32View(wasm.memory, shared)
  view.set([1, 2, 3, 4])
  const sharedSum = shared.sum()
  shared.fill(5)
  const sharedAfterFill = Array.from(view)
  shared.free()

  return {
    lerp: lerpValue,
    scaled,
    vectorLength,
    vectorSum,
    sharedSum,
    sharedAfterFill,
  }
}
