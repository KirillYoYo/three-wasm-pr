import {useEffect, useState} from 'react'
import {runTransferDemo, type TransferDemo} from '../wasm/transfer.ts'

export function TransferPanel() {
    const [demo, setDemo] = useState<TransferDemo | null>(null)
    const [error, setError] = useState<string | null>(null)
    console.log('demo', demo)

    useEffect(() => {
        let cancelled = false
        void runTransferDemo()
            .then((result) => {
                if (!cancelled) setDemo(result)
            })
            .catch((reason: unknown) => {
                if (!cancelled) {
                    setError(reason instanceof Error ? reason.message : String(reason))
                }
            })
        return () => {
            cancelled = true
        }
    }, [])

    return (
        <aside className="transfer-panel">
            <h2>wasm → js</h2>
            {error ? <p>{error}</p> : null}
            {!demo && !error ? <p>загрузка…</p> : null}
            {demo ? (
                <dl>
                    <div>
                        <dt>f32</dt>
                        <dd>lerp(0, 10, 0.25) = {demo.lerp}</dd>
                    </div>
                    <div>
                        <dt>Float32Array</dt>
                        <dd>[1, 2, 3] × 2 = [{demo.scaled.join(', ')}]</dd>
                    </div>
                    <div>
                        <dt>Vector3</dt>
                        <dd>
                            |(3, 4, 0)| = {demo.vectorLength}; (1, 2, 3) + (4, 5, 6) = (
                            {demo.vectorSum.join(', ')})
                        </dd>
                    </div>
                    <div>
                        <dt>Memory</dt>
                        <dd>
                            sum [1, 2, 3, 4] = {demo.sharedSum}; fill(5) = [
                            {demo.sharedAfterFill.join(', ')}]
                        </dd>
                    </div>
                </dl>
            ) : null}
        </aside>
    )
}