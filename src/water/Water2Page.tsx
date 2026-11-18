import {Canvas, useFrame, useThree} from '@react-three/fiber/legacy'
import {useEffect, useRef, useState} from 'react'
import {
    DataTexture,
    FloatType,
    GLSL3,
    NearestFilter,
    NoColorSpace,
    RGBAFormat,
    ShaderMaterial,
} from 'three'
import init, {Pixels, WaterConfig, type InitOutput} from '../../wasm/rust-engine/pkg/rust_engine.js'
import {pixelFragmentShader, pixelVertexShader} from './pixelShader.ts'

type WasmPixels = {
    wasm: InitOutput
    pixels: Pixels
    config: WaterConfig
}

const HIT_RADIUS = 4
const HIT_FORCE = 4
const HIT_EDGE = 20

function screenPixels(width: number, height: number, pixelRatio: number) {
    return {
        width: Math.max(1, Math.round(width * pixelRatio)),
        height: Math.max(1, Math.round(height * pixelRatio)),
    }
}

function clickDisk(pixels: Pixels, px: number, py: number, width: number, height: number) {
    const edge = Math.min(HIT_EDGE, HIT_RADIUS)
    const bands = new Map<number, number[]>()
    for (let y = py - HIT_RADIUS; y <= py + HIT_RADIUS; y++) {
        if (y < 0 || y >= height) continue
        for (let x = px - HIT_RADIUS; x <= px + HIT_RADIUS; x++) {
            if (x < 0 || x >= width) continue
            const dist = Math.hypot(x - px, y - py)
            if (dist > HIT_RADIUS) continue
            const remain = HIT_RADIUS - dist
            const t = remain >= edge ? 1 : remain / edge
            const level = Math.round(t * t * (3 - 2 * t) * 32)
            if (level === 0) continue
            const band = bands.get(level)
            if (band) band.push(y * width + x)
            else bands.set(level, [y * width + x])
        }
    }
    for (const [level, indices] of bands) {
        pixels.click(new Uint32Array(indices), (HIT_FORCE * level) / 32)
    }
}

function PixelField({
                        onSize,
                    }: {
    onSize: (width: number, height: number) => void
}) {
    const gl = useThree((state) => state.gl)
    const size = useThree((state) => state.size)
    const pixelRatio = gl.getPixelRatio()
    const {width, height} = screenPixels(size.width, size.height, pixelRatio)
    const field = useRef<WasmPixels | null>(null)
    const texture = useRef<DataTexture | null>(null)
    const [material, setMaterial] = useState<ShaderMaterial | null>(null)

    useEffect(() => {
        let cancelled = false
        let pixels: Pixels | null = null
        let config: WaterConfig | null = null
        const nextTexture = new DataTexture(
            new Float32Array(width * height * 4),
            width,
            height,
        )
        nextTexture.format = RGBAFormat
        nextTexture.type = FloatType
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
                nextTexture.image = {data: view, width, height}
                nextTexture.needsUpdate = true
                field.current = {wasm, pixels, config}
                onSize(width, height)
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
    }, [width, height, onSize])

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
            clickDisk(current.pixels, px, py, width, height)
        }
        canvas.addEventListener('pointerdown', onPointerDown)
        return () => canvas.removeEventListener('pointerdown', onPointerDown)
    }, [gl, width, height])

    useFrame((_, delta) => {
        const current = field.current
        const currentTexture = texture.current
        if (!current || !currentTexture) return
        current.pixels.step(delta, current.config)

        if (material) {
            material.uniforms.uTime.value += delta
        }

        currentTexture.needsUpdate = true
    })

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
    const reportSize = useRef((nextWidth: number, nextHeight: number) => {
        setWidth(nextWidth)
        setHeight(nextHeight)
    })

    return (
        <>
            <Canvas
                orthographic
                camera={{position: [0, 0, 1], near: 0.1, far: 2}}
                gl={{antialias: false}}
            >
                <PixelField onSize={reportSize.current}/>
            </Canvas>
            <aside className="transfer-panel">
                <h2>water2</h2>
                <p>
                    {width > 0
                        ? `${width}×${height} пикселей. Высота и горизонтальная скорость по x и z.`
                        : 'Считаю пиксели экрана…'}
                </p>
            </aside>
        </>
    )
}