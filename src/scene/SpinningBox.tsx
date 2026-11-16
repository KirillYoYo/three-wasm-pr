import { useFrame } from '@react-three/fiber'
import { useEffect, useMemo, useRef, useState } from 'react'
import { BufferAttribute, BufferGeometry } from 'three'
import type { Mesh } from 'three'
import init, {
  box_positions,
  engine_ready,
} from '../../wasm/rust-engine/pkg/rust_engine.js'

const BOX_SIZE = 1.4

export function SpinningBox() {
  const mesh = useRef<Mesh>(null)
  const [positions, setPositions] = useState<Float32Array | null>(null)

  useEffect(() => {
    let cancelled = false

    void (async () => {
      await init()
      if (cancelled || !engine_ready()) return
      setPositions(box_positions(BOX_SIZE))
    })()

    return () => {
      cancelled = true
    }
  }, [])

  const geometry = useMemo(() => {
    if (!positions) return null
    const next = new BufferGeometry()
    next.setAttribute('position', new BufferAttribute(positions, 3))
    next.computeVertexNormals()
    return next
  }, [positions])

  useEffect(() => {
    return () => {
      geometry?.dispose()
    }
  }, [geometry])

  useFrame((_, delta) => {
    if (!mesh.current) return
    mesh.current.rotation.x += delta * 0.4
    mesh.current.rotation.y += delta * 0.7
  })

  if (!geometry) return null

  return (
    <mesh ref={mesh} geometry={geometry}>
      <meshStandardMaterial color="#c084fc" roughness={0.35} metalness={0.15} />
    </mesh>
  )
}
