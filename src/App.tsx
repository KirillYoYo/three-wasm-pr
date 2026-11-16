import { Canvas } from '@react-three/fiber'
import { SpinningBox } from './scene/SpinningBox.tsx'
import { TransferPanel } from './scene/TransferPanel.tsx'

export default function App() {
  return (
    <>
      <Canvas camera={{ position: [2.4, 1.6, 3.2], fov: 50 }}>
        <color attach="background" args={['#16171d']} />
        <ambientLight intensity={0.45} />
        <directionalLight position={[4, 6, 3]} intensity={2.2} />
        <SpinningBox />
      </Canvas>
      <TransferPanel />
    </>
  )
}
