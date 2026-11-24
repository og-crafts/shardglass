import { useRef, useState } from 'react'
import { request, type Answer, type Cluster } from '../lib/api'
import { curl, DSL, PATHS, requestAt, requests } from '../lib/console'
import { parse, pretty } from '../lib/json'
import { copy, Err, text, useLoad } from '../ui'
import { Editor } from '../Editor'
export function Console({ c, value, onChange }: { c: Cluster; value: string; onChange: (s: string) => void }) {
  const [res, setRes] = useState<(Answer & { what: string; on: string }) | null>(null), [err, setErr] = useState(''), [busy, setBusy] = useState(false), pos = useRef(0), sending = useRef(false), [copied, setCopied] = useState(false)
  const names = useLoad(c.id, async () => { const r = await request(c.id, 'GET', '/_cat/indices?format=json&h=index'); return r && r.status < 400 ? (JSON.parse(r.body) as any[]).map((x) => x.index as string) : [] })
  const here = (p = pos.current) => requestAt(value, p) ?? (requests(value).length === 1 ? requests(value)[0] : null)
  async function go(p?: number) {
    const r = here(p); if (!r) return setErr('Put the cursor in a request, such as GET /_cat/indices.')
    if (sending.current) return
    sending.current = true; setBusy(true); setErr('')
    try { const a = await request(c.id, r.method, r.path, r.body); if (a) setRes({ ...a, what: `${r.method} ${r.path}`, on: c.name }) } catch (e) { setErr(text(e)) } finally { sending.current = false; setBusy(false) }
  }
  let out = res?.body ?? ''; try { out = pretty(parse(out)) } catch { /* shown as it came */ }
  return <section className="console"><header className="top"><h1>Console</h1><button onClick={() => { const r = here(); if (r) void copy(curl(c.url, r)).then(() => { setCopied(true); setTimeout(() => setCopied(false), 1500) }) }}>{copied ? 'Copied' : 'Copy as curl'}</button><button className="main" disabled={busy} onClick={() => go()}>{busy ? 'Sending…' : 'Send'}</button></header><Err>{err}</Err>
    <div className="split"><Editor label="Requests" plain value={value} onChange={onChange} onRun={go} onCursor={(p) => { pos.current = p }} words={[...PATHS, ...DSL, ...(names.data ?? []), 'GET', 'POST', 'PUT', 'DELETE']} />
      <div className="answer">{res && <p className={res.status >= 400 ? 'err' : 'quiet'}>{res.on} · {res.what} · {res.status} · {res.ms} ms{res.truncated ? ' · cut at 32 MB' : ''}</p>}<Editor label="Response" value={out} /></div></div></section>
}
