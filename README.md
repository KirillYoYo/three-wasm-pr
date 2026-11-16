# three-wasm-pr

Vite + React + TypeScript + Three.js + React Three Fiber.

```bash
npm install
npm run build:wasm
npm run dev
```

`npm run build:wasm` compiles `wasm/rust-engine` with wasm-pack (`--target web`) into `wasm/rust-engine/pkg`. Run it before the dev server. That package is generated and is not committed.

| Script                 | What it does                          |
| ---------------------- | ------------------------------------- |
| `npm run dev`          | Dev server                            |
| `npm run build:wasm`   | Build the Rust crate to Wasm          |
| `npm run build`        | Wasm, typecheck, and production build |
| `npm run preview`      | Preview the production build          |
| `npm run lint`         | Oxlint                                |
| `npm run format`       | Prettier write                        |
| `npm run format:check` | Prettier check                        |
