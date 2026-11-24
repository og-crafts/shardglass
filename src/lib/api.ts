import { invoke, isTauri } from '@tauri-apps/api/core'
import { listen } from '@tauri-apps/api/event'

export type Env = 'local' | 'dev' | 'qa' | 'prod'
export interface AiRules { access: 'off' | 'read' | 'write'; allow: string[]; mask: string[]; shareValues: boolean }
export interface Cluster { id: string; name: string; url: string; env: Env; auth: 'none' | 'basic' | 'apikey' | 'bearer'; username: string; insecure: boolean; caPem: string; proxy: string; timeoutS: number; readOnly: boolean; ai: AiRules }
export interface Secret { password: string; apiKey: string; token: string; clientCert: string; clientKey: string }
export interface Connection { id: string; name: string; kind: 'anthropic' | 'openai'; baseUrl: string; model: string }
export interface Settings { mcpOn: boolean; mcpPort: number; connections: Connection[]; theme: string }
export interface Answer { status: number; ms: number; body: string; product: string; truncated: boolean }
export interface Confirm { class: string; typed: boolean; name: string; env: Env; method: string; path: string }
export interface Approval { id: string; who: string; cluster: string; env: Env; method: string; path: string; body: string }

const desktop = isTauri()
/** `raw` is text: numbers in documents must not pass through JSON.parse. */
export async function call<T>(cmd: string, args: object = {}): Promise<T> {
  if (desktop) return invoke<T>('call', { cmd, args })
  const r = await fetch('/__call', { method: 'POST', headers: { 'content-type': 'application/json' }, body: JSON.stringify({ cmd, args }) })
  const v = await r.json()
  if ('err' in v) throw v.err
  return v.ok
}
export function onEvent(f: (e: any) => void): () => void {
  if (desktop) { const p = listen('app', (e) => f(e.payload)); return () => { void p.then((u) => u()) } }
  let live = true
  void (async () => { while (live) { try { const r = await fetch('/__call', { method: 'POST', body: JSON.stringify({ cmd: '__events', args: {} }) }); for (const e of (await r.json()).ok ?? []) if (live) f(e) } catch { await new Promise((r) => setTimeout(r, 1000)) } } })()
  return () => { live = false }
}

let asker: (c: Confirm) => Promise<string | null> = async () => null
export const setAsker = (f: typeof asker) => { asker = f }
/** A request by the person; asks first when the core says so. null: they decided against it. */
export async function request(cluster: string, method: string, path: string, body?: string): Promise<Answer | null> {
  const first = await call<Answer | { needsConfirm: Confirm }>('request', { cluster, method, path, body: body ?? null, confirm: null })
  if (!('needsConfirm' in first)) return first
  const confirm = await asker(first.needsConfirm)
  if (confirm === null) return null
  const r = await call<Answer | { needsConfirm: Confirm }>('request', { cluster, method, path, body: body ?? null, confirm })
  if ('needsConfirm' in r) throw 'That wasn’t the cluster’s name. Nothing was sent.'
  return r
}
/** Same, but errors from the cluster throw. */
export async function ask(cluster: string, method: string, path: string, body?: string): Promise<Answer | null> {
  const r = await request(cluster, method, path, body)
  if (r && r.status >= 400) throw reason(r)
  return r
}
export function reason(r: Answer): string {
  try {
    const e = JSON.parse(r.body).error
    const why = typeof e === 'string' ? e : e?.root_cause?.[0]?.reason ?? e?.reason ?? e?.type
    return `${r.status}: ${why ?? r.body.slice(0, 300)}`
  } catch { return `${r.status}: ${r.body.slice(0, 300) || 'no details'}` }
}
