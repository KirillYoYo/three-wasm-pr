import { Canvas, useFrame } from '@react-three/fiber'
import { useEffect, useMemo, useRef, useState, type RefObject } from 'react'
import { Color, CylinderGeometry, InstancedMesh, Object3D } from 'three'
import init, { Water } from '../../wasm/rust-engine/pkg/rust_engine.js'

const COLS = 58
const ROWS = 44
const HEX_SIZE = 0.32
const STRIDE = 5

type DropParams = {
  radius: number
  speed: number
  weight: number
  maxTilt: number
}

const TILT_REFERENCE = 0.2

function clampTilt(angle: number, maxTilt: number) {
  const scaled = (angle / TILT_REFERENCE) * maxTilt
  return Math.max(-maxTilt, Math.min(maxTilt, scaled))
}

function tileScale(height: number) {
  return Math.min(1.9, Math.max(0.42, 1 + height * 0.78))
}

type LoadedWater = {
  memory: WebAssembly.Memory
  water: Water
}

function tilesView(memory: WebAssembly.Memory, water: Water) {
  return new Float32Array(memory.buffer, water.ptr(), water.len())
}

function WaterField({
  loaded,
  params,
}: {
  loaded: LoadedWater
  params: RefObject<DropParams>
}) {
  const mesh = useRef<InstancedMesh>(null)
  const drops = useRef<Array<{ x: number; z: number }>>([])
  const dummy = useMemo(() => new Object3D(), [])
  const color = useMemo(() => new Color(), [])
  const geometry = useMemo(() => {
    const next = new CylinderGeometry(
      loaded.water.hex_size(),
      loaded.water.hex_size(),
      0.1,
      6,
    )
    next.rotateY(Math.PI / 2)
    return next
  }, [loaded.water])

  useEffect(() => {
    const current = mesh.current
    if (!current) return
    current.frustumCulled = false
    const paint = new Color('#1d4e89')
    for (let i = 0; i < loaded.water.count(); i += 1) {
      current.setColorAt(i, paint)
    }
    if (current.instanceColor) current.instanceColor.needsUpdate = true
  }, [loaded.water])

  useFrame((_, dt) => {
    const current = mesh.current
    if (!current) return
    const { water, memory } = loaded
    const { radius, speed, weight } = params.current
    for (const drop of drops.current) {
      water.drop_at(drop.x, drop.z, radius, speed, weight)
    }
    drops.current.length = 0
    water.step(Math.min(dt, 0.05))

    const tiles = tilesView(memory, water)
    const count = water.count()
    for (let i = 0; i < count; i += 1) {
      const base = i * STRIDE
      const x = tiles[base]
      const z = tiles[base + 1]
      const height = tiles[base + 2]
      const maxTilt = params.current.maxTilt
      dummy.position.set(x, height, z)
      dummy.rotation.set(
        clampTilt(tiles[base + 3], maxTilt),
        0,
        clampTilt(tiles[base + 4], maxTilt),
      )
      const scale = tileScale(height)
      dummy.scale.set(scale, scale, scale)
      dummy.updateMatrix()
      current.setMatrixAt(i, dummy.matrix)

      const crest = Math.max(-1, Math.min(1, height / 0.34))
      color.setRGB(
        0.05 + Math.max(crest, 0) * 0.45,
        0.28 + crest * 0.22,
        0.55 + Math.max(crest, 0) * 0.35 + Math.max(-crest, 0) * 0.15,
      )
      current.setColorAt(i, color)
    }
    current.instanceMatrix.needsUpdate = true
    if (current.instanceColor) current.instanceColor.needsUpdate = true
  })

  const spanX = loaded.water.span_x()
  const spanZ = loaded.water.span_z()
  const dropAt = (x: number, z: number) => {
    drops.current.push({ x, z })
  }

  return (
    <>
      <instancedMesh
        ref={mesh}
        args={[geometry, undefined, loaded.water.count()]}
        onPointerDown={(event) => {
          event.stopPropagation()
          dropAt(event.point.x, event.point.z)
        }}
      >
        <meshStandardMaterial roughness={0.55} metalness={0.02} />
      </instancedMesh>
      <mesh
        position={[0, 4, 0]}
        rotation={[-Math.PI / 2, 0, 0]}
        onPointerDown={(event) => {
          event.stopPropagation()
          dropAt(event.point.x, event.point.z)
        }}
      >
        <planeGeometry args={[spanX + HEX_SIZE * 4, spanZ + HEX_SIZE * 4]} />
        <meshBasicMaterial transparent opacity={0} depthWrite={false} />
      </mesh>
    </>
  )
}

function TopCamera({ distance }: { distance: number }) {
  const applied = useRef(false)
  useFrame(({ camera }) => {
    if (applied.current) return
    camera.up.set(0, 0, -1)
    camera.position.set(0, distance, 0)
    camera.lookAt(0, 0, 0)
    camera.updateProjectionMatrix()
    applied.current = true
  })
  return null
}

export function WaterPage() {
  const params = useRef<DropParams>({
    radius: 3.2,
    speed: 8,
    weight: 2,
    maxTilt: (24 * Math.PI) / 180,
  })
  const [radius, setRadius] = useState(3.2)
  const [speed, setSpeed] = useState(8)
  const [weight, setWeight] = useState(2)
  const [tilt, setTilt] = useState(24)
  const [loaded, setLoaded] = useState<LoadedWater | null>(null)
  const [error, setError] = useState<string | null>(null)

  useEffect(() => {
    params.current = {
      radius,
      speed,
      weight,
      maxTilt: (tilt * Math.PI) / 180,
    }
  }, [radius, speed, weight, tilt])

  useEffect(() => {
    let water: Water | null = null
    let cancelled = false
    void (async () => {
      try {
        const wasm = await init()
        water = new Water(COLS, ROWS, HEX_SIZE)
        if (cancelled) {
          water.free()
          return
        }
        setLoaded({ memory: wasm.memory, water })
      } catch (reason) {
        if (!cancelled) {
          setError(reason instanceof Error ? reason.message : String(reason))
        }
      }
    })()
    return () => {
      cancelled = true
      water?.free()
    }
  }, [])

  const distance = loaded
    ? fitDistance(loaded.water.span_x(), loaded.water.span_z())
    : 40

  return (
    <>
      <Canvas camera={{ position: [0, 40, 0], fov: 40 }}>
        <color attach="background" args={['#071018']} />
        <ambientLight intensity={0.7} />
        <directionalLight position={[6, 10, 4]} intensity={2.4} />
        <TopCamera distance={distance} />
        {loaded ? <WaterField loaded={loaded} params={params} /> : null}
      </Canvas>
      <aside className="transfer-panel">
        <h2>вода</h2>
        <p>Сначала вниз уходит плитка под курсором, затем пятно по размеру.</p>
        {error ? <p>{error}</p> : null}
        <label>
          размер {radius.toFixed(1)}
          <input
            type="range"
            min={0.8}
            max={8}
            step={0.1}
            value={radius}
            onChange={(event) => setRadius(Number(event.target.value))}
          />
        </label>
        <label>
          скорость {speed.toFixed(1)}
          <input
            type="range"
            min={1}
            max={20}
            step={0.1}
            value={speed}
            onChange={(event) => setSpeed(Number(event.target.value))}
          />
        </label>
        <label>
          вес {weight.toFixed(1)}
          <input
            type="range"
            min={0.2}
            max={5}
            step={0.1}
            value={weight}
            onChange={(event) => setWeight(Number(event.target.value))}
          />
        </label>
        <label>
          наклон {tilt.toFixed(0)}°
          <input
            type="range"
            min={0}
            max={45}
            step={1}
            value={tilt}
            onChange={(event) => setTilt(Number(event.target.value))}
          />
        </label>
      </aside>
    </>
  )
}

function fitDistance(spanX: number, spanZ: number) {
  const fov = (40 * Math.PI) / 180
  const half = Math.tan(fov / 2)
  const aspect = window.innerWidth / Math.max(window.innerHeight, 1)
  return Math.max(spanZ / 2 / half, spanX / 2 / (half * aspect)) * 1.2
}