import { defineConfig } from 'vite'
import react from '@vitejs/plugin-react'
// SHARDGLASS_BRIDGE is set only for browser checks (crates/core/examples/bridge.rs)
const bridge = process.env.SHARDGLASS_BRIDGE
export default defineConfig({ plugins: [react()], base: './', clearScreen: false, server: { port: 5199, strictPort: true, proxy: bridge ? { '/__call': bridge } : undefined } })
