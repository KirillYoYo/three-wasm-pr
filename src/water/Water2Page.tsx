import {Canvas, useFrame, useThree} from '@react-three/fiber/legacy'
import {useEffect, useRef, useState} from 'react'
import {
    DataTexture,
    GLSL3,
    HalfFloatType,
    NearestFilter,
    NoColorSpace,
    RGFormat,
    ShaderMaterial,
    Vector3,
} from 'three'
import init, {Pixels, WaterConfig, type InitOutput} from '../../wasm/rust-engine/pkg/rust_engine.js'
import {pixelFragmentShader, pixelVertexShader} from './pixelShader.ts'

type WasmPixels = {
    wasm: InitOutput
    pixels: Pixels
    config: WaterConfig
}

const RADIUS_MIN = 4
const RADIUS_MAX = 32
const FORCE_MIN = 1
const FORCE_MAX = 5
// Направление на свет. +x вправо, +z вверх экрана, +y к камере.
const LIGHT_X = 1
const LIGHT_Y = 0.65
const LIGHT_Z = 0
const RAIN_RADIUS = 2
const RAIN_EDGE = 2
const RAIN_FORCE = 1.6
const RAIN_PER_SECOND = 14
const RAIN_MAX_PER_FRAME = 8

function screenPixels(width: number, height: number, pixelRatio: number) {
    return {
        width: Math.max(1, Math.round(width * pixelRatio)),
        height: Math.max(1, Math.round(height * pixelRatio)),
    }
}

function clickDisk(
    pixels: Pixels,
    px: number,
    py: number,
    width: number,
    height: number,
    radius: number,
    force: number,
    edge: number,
) {
    const soft = Math.min(edge, radius)
    const bands = new Map<number, number[]>()
    for (let y = py - radius; y <= py + radius; y++) {
        if (y < 0 || y >= height) continue
        for (let x = px - radius; x <= px + radius; x++) {
            if (x < 0 || x >= width) continue
            const dist = Math.hypot(x - px, y - py)
            if (dist > radius) continue
            const remain = radius - dist
            const t = remain >= soft ? 1 : remain / soft
            const level = Math.round(t * t * (3 - 2 * t) * 32)
            if (level === 0) continue
            const band = bands.get(level)
            if (band) band.push(y * width + x)
            else bands.set(level, [y * width + x])
        }
    }
    for (const [level, indices] of bands) {
        pixels.click(new Uint32Array(indices), (force * level) / 32)
    }
}

function clickDiskRandom(pixels: Pixels, px: number, py: number, width: number, height: number) {
    const radius = Math.round(RADIUS_MIN + Math.random() * (RADIUS_MAX - RADIUS_MIN))
    const force = FORCE_MIN + Math.random() * (FORCE_MAX - FORCE_MIN)
    const edge = Math.max(1, Math.round(radius * (0.35 + Math.random() * 0.45)))
    clickDisk(pixels, px, py, width, height, radius, force, edge)
}

function PixelField({
                        onSize,
                        raining,
                    }: {
    onSize: (width: number, height: number) => void
    raining: boolean
}) {
    const gl = useThree((state) => state.gl)
    const size = useThree((state) => state.size)
    const pixelRatio = gl.getPixelRatio()
    const {width, height} = screenPixels(size.width, size.height, pixelRatio)
    const invalidate = useThree((state) => state.invalidate)
    const field = useRef<WasmPixels | null>(null)
    const texture = useRef<DataTexture | null>(null)
    const [material, setMaterial] = useState<ShaderMaterial | null>(null)
    const rainingRef = useRef(raining)
    const rainLeft = useRef(0)
    const lastTick = useRef(0)
    rainingRef.current = raining

    useEffect(() => {
        let cancelled = false
        let pixels: Pixels | null = null
        let config: WaterConfig | null = null
        const nextTexture = new DataTexture(
            new Uint16Array(width * height * 2),
            width,
            height,
        )
        nextTexture.format = RGFormat
        nextTexture.type = HalfFloatType
        nextTexture.colorSpace = NoColorSpace
        nextTexture.magFilter = NearestFilter
        nextTexture.minFilter = NearestFilter
        nextTexture.generateMipmaps = false
        nextTexture.flipY = false
        nextTexture.needsUpdate = true
        texture.current = nextTexture

        const nextMaterial = new ShaderMaterial({
            glslVersion: GLSL3,
            vertexShader: pixelVertexShader,
            fragmentShader: pixelFragmentShader,
            uniforms: {
                pixels: {value: nextTexture},
                uTime: {value: 0},
                uLight: {value: new Vector3(LIGHT_X, LIGHT_Y, LIGHT_Z)},
            },
            depthTest: false,
            depthWrite: false,
            toneMapped: false,
        })
        setMaterial(nextMaterial)

        void (async () => {
            try {
                const wasm = await init()
                pixels = new Pixels(width, height)
                config = new WaterConfig()
                if (cancelled) {
                    pixels.free()
                    config.free()
                    return
                }
                console.log('pixels', pixels)
                const view = new Float32Array(wasm.memory.buffer, pixels.ptr(), pixels.len())
                console.log('view', view)
                const display = new Uint16Array(
                    wasm.memory.buffer,
                    pixels.display_ptr(),
                    pixels.display_len(),
                )
                nextTexture.image = {data: display, width, height}
                nextTexture.needsUpdate = true
                field.current = {wasm, pixels, config}
                onSize(width, height)
                invalidate()
            } catch (reason) {
                if (!cancelled) onSize(0, 0)
                console.error(reason)
            }
        })()

        return () => {
            cancelled = true
            field.current = null
            pixels?.free()
            config?.free()
            nextTexture.dispose()
            nextMaterial.dispose()
            if (texture.current === nextTexture) texture.current = null
            setMaterial((current) => (current === nextMaterial ? null : current))
        }
    }, [width, height, onSize, invalidate])

    useEffect(() => {
        const canvas = gl.domElement
        const onPointerDown = (event: PointerEvent) => {
            const current = field.current
            if (!current) return
            const rect = canvas.getBoundingClientRect()
            const px = Math.floor(((event.clientX - rect.left) / rect.width) * width)
            const fromTop = Math.floor(((event.clientY - rect.top) / rect.height) * height)
            if (px < 0 || fromTop < 0 || px >= width || fromTop >= height) return
            const py = height - 1 - fromTop
            clickDiskRandom(current.pixels, px, py, width, height)
            invalidate()
        }
        canvas.addEventListener('pointerdown', onPointerDown)
        return () => canvas.removeEventListener('pointerdown', onPointerDown)
    }, [gl, width, height, invalidate])

    useFrame((_, delta) => {
        const current = field.current
        const currentTexture = texture.current
        if (!current || !currentTexture) return
        const now = performance.now()
        const waited = lastTick.current ? (now - lastTick.current) / 1000 : 0
        lastTick.current = now
        // A loop that was asleep reports delta 0 on the wake frame, and restarting it keeps doing that.
        const stepDelta = delta > 0 ? delta : Math.min(waited, 1 / 20)
        if (rainingRef.current) {
            rainLeft.current += stepDelta * RAIN_PER_SECOND
            const drops = Math.min(RAIN_MAX_PER_FRAME, Math.floor(rainLeft.current))
            rainLeft.current -= drops
            for (let i = 0; i < drops; i++) {
                const px = Math.floor(Math.random() * width)
                const py = Math.floor(Math.random() * height)
                clickDisk(current.pixels, px, py, width, height, RAIN_RADIUS, RAIN_FORCE, RAIN_EDGE)
            }
        } else {
            rainLeft.current = 0
        }
        const moving = current.pixels.step(stepDelta, current.config)

        if (material) {
            material.uniforms.uTime.value += stepDelta
        }

        currentTexture.needsUpdate = true
        if (moving || rainingRef.current) {
            invalidate()
            setTimeout(invalidate, 0)
        }
    })

    useEffect(() => {
        if (raining) invalidate()
    }, [raining, invalidate])

    if (!material) return null

    return (
        <mesh frustumCulled={false} material={material}>
            <planeGeometry args={[2, 2]}/>
        </mesh>
    )
}

export function Water2Page() {
    const [width, setWidth] = useState(0)
    const [height, setHeight] = useState(0)
    const [raining, setRaining] = useState(false)
    const reportSize = useRef((nextWidth: number, nextHeight: number) => {
        setWidth(nextWidth)
        setHeight(nextHeight)
    })

    return (
        <>
            <Canvas
                frameloop="demand"
                orthographic
                camera={{position: [0, 0, 1], near: 0.1, far: 2}}
                gl={{antialias: false}}
            >
                <PixelField onSize={reportSize.current} raining={raining}/>
            </Canvas>
            <aside className="transfer-panel">
                <h2>water2</h2>
                <p>
                    {width > 0
                        ? `${width}×${height} пикселей. Высота и горизонтальная скорость по x и z.`
                        : 'Считаю пиксели экрана…'}
                </p>
                <button type="button" aria-pressed={raining} onClick={() => setRaining((on) => !on)}>
                    {raining ? 'дождь идёт' : 'дождь'}
                </button>
            </aside>
        </>
    )
}