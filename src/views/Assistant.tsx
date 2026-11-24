import { useEffect, useRef, useState } from 'react'
import { call, onEvent, type Cluster, type Connection } from '../lib/api'
import { Dialog, Err, text } from '../ui'
import type { Query } from './Search'
type Line = { who: 'you' | 'ai' | 'step'; text: string } | { who: 'query'; q: Query; why?: string }
export function Assistant({ c, connections, onQuery, onSettings, onEdit }: { c: Cluster; connections: Connection[]; onQuery: (q: Query) => void; onSettings: () => void; onEdit: () => void }) {
  const [conn, setConn] = useState(connections[0]?.id ?? ''), [chat, setChat] = useState(''), [lines, setLines] = useState<Line[]>([]), [draft, setDraft] = useState(''), [busy, setBusy] = useState(false), [err, setErr] = useState(''), [host, setHost] = useState<string | null>(null)
  const id = useRef(''), agreed = useRef<string | null>(null), end = useRef<HTMLDivElement>(null)
  useEffect(() => onEvent((e) => { if (e.event !== 'chat' || e.chat !== id.current) return; setLines((l) => [...l, e.text ? { who: 'ai', text: e.text } : e.query ? { who: 'query', q: { index: e.query.index ?? '', lang: e.query.language, text: e.query.text }, why: e.query.why } : { who: 'step', text: `${e.tool.replace(/_/g, ' ')}${e.index ? ` · ${e.index}` : ''}` }]) }), [])
  const reset = () => { if (id.current) void call('ai.stop', { chat: id.current }); id.current = ''; setChat(''); setLines([]); setErr(''); setBusy(false) }
  useEffect(() => { agreed.current = null; reset() }, [c.id, conn]); useEffect(() => end.current?.scrollIntoView({ block: 'end' }), [lines])
  async function send(t = draft) {
    if (!t.trim()) return; setErr('')
    try {
      if (!id.current) { const r = await call<{ chat?: string; needsConsent?: string }>('ai.new', { cluster: c.id, connection: conn, agreedHost: agreed.current }); if (r.needsConsent) return setHost(r.needsConsent); id.current = r.chat!; setChat(r.chat!) }
      const mine = id.current; setBusy(true); setDraft(''); setLines((l) => [...l, { who: 'you', text: t }])
      try { await call('ai.send', { chat: mine, text: t }) } catch (e) { if (mine === id.current) { setErr(text(e)); setDraft(t) } } finally { if (mine === id.current) setBusy(false) }
    } catch (e) { setErr(text(e)) }
  }
  if (!connections.length) return <aside className="assistant"><h2>Assistant</h2><p>Connect your own key or a model on this computer. Nothing is sent until you do.</p><button className="main" onClick={onSettings}>Connect a model</button></aside>
  if (c.ai.access === 'off') return <aside className="assistant"><h2>Assistant</h2><p>AI has no access to {c.name}. You choose what it may see and do.</p><button className="main" onClick={onEdit}>Set AI access</button></aside>
  return <aside className="assistant" aria-label="Assistant"><div className="row"><h2>Assistant</h2><select aria-label="Model" value={conn} onChange={(e) => setConn(e.target.value)}>{connections.map((x) => <option key={x.id} value={x.id}>{x.name}</option>)}</select><button onClick={reset} disabled={!chat}>New</button></div>
    <p className="quiet">{c.name} · {c.ai.access === 'write' ? 'asks before changes' : 'reads only'} · {c.ai.shareValues ? 'sees document values' : 'no document values'}</p>
    <div className="lines" role="log">{!lines.length && <div className="starts">{['What needs attention on this cluster?', 'Help me write a query', 'Review the mapping of an index'].map((x) => <button key={x} onClick={() => setDraft(x)}>{x}</button>)}</div>}
      {lines.map((l, i) => l.who === 'query' ? <div key={i} className="proposal">{l.why && <p>{l.why}</p>}<pre>{l.q.text}</pre><button onClick={() => onQuery(l.q)}>Open in Search</button></div> : <p key={i} className={l.who}>{l.text}</p>)}<div ref={end} /></div>
    <Err>{err}</Err><form className="say" onSubmit={(e) => { e.preventDefault(); void send() }}><textarea aria-label="Message" placeholder="Ask about this cluster" value={draft} onChange={(e) => setDraft(e.target.value)} onKeyDown={(e) => { if (e.key === 'Enter' && !e.shiftKey && !e.nativeEvent.isComposing) { e.preventDefault(); if (!busy) void send() } }} />{busy ? <button type="button" onClick={() => call('ai.stop', { chat })}>Stop</button> : <button className="main">Send</button>}</form>
    {host && <Dialog title={`Send to ${host}?`} onClose={() => setHost(null)}><p>Your messages go to {host}, along with what the assistant looks up on {c.name}: index names, field names, health and {c.ai.shareValues ? 'document values' : 'counts, but not document values'}. Passwords and keys of the cluster are never sent.</p><div className="actions"><span /><button onClick={() => setHost(null)}>Cancel</button><button className="main" onClick={() => { agreed.current = host; setHost(null); void send() }}>Send</button></div></Dialog>}</aside>
}
