import { useEffect, useState } from 'react'
import { Canvas } from '@react-three/fiber'
import { SpinningBox } from './scene/SpinningBox.tsx'
import { TransferPanel } from './scene/TransferPanel.tsx'
import { WaterPage } from './water/WaterPage.tsx'
import { Water2Page } from './water/Water2Page.tsx'

export default function App() {
  const [hash, setHash] = useState(() => window.location.hash)

  useEffect(() => {
    const onHash = () => setHash(window.location.hash)
    window.addEventListener('hashchange', onHash)
    return () => window.removeEventListener('hashchange', onHash)
  }, [])

  const water = hash === '#/water'
  const water2 = hash === '#/water2'

  return (
    <>
      <nav className="nav">
        <a href="#/">демо</a>
        <a href="#/water">вода</a>
        <a href="#/water2">water2</a>
      </nav>
      {water ? (
        <WaterPage />
      ) : water2 ? (
        <Water2Page />
      ) : (
        <>
          <Canvas camera={{ position: [2.4, 1.6, 3.2], fov: 50 }}>
            <color attach="background" args={['#16171d']} />
            <ambientLight intensity={0.45} />
            <directionalLight position={[4, 6, 3]} intensity={2.2} />
            <SpinningBox />
          </Canvas>
          <TransferPanel />
        </>
      )}
    </>
  )
}
