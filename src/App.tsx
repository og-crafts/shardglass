import { useEffect, useRef, useState } from 'react'
import { call, onEvent, setAsker, type Approval, type Cluster, type Confirm, type Settings as S } from './lib/api'
import { AboutDialog, applyTheme, device, Shell, UpdateButton, UpdateNotice, useDialogs, useMenuDismiss, useToast, useUpdates, type IconName, type Section, type Theme } from '../kit/ui'
import { Dialog, Env, Err, text } from './ui'
import { ClusterForm } from './views/ClusterForm'
import { Home, Overview } from './views/Overview'
import { Indices } from './views/Indices'
import { Search, type Query } from './views/Search'
import { Console } from './views/Console'
import { More } from './views/More'
import { Assistant } from './views/Assistant'
import { Activity, Settings } from './views/Settings'
type View = 'home' | 'overview' | 'search' | 'indices' | 'console' | 'more' | 'settings' | 'activity'
interface Work { history?: Query[]; console: Record<string, string>; query: Record<string, Query>; saved: (Query & { name: string })[] }
const fresh: Query = { index: '', lang: 'lucene', text: '*' }
const ICON: Partial<Record<View, IconName>> = { overview: 'eye', search: 'search', indices: 'collections', console: 'runner', more: 'panel' }
export function App() {
  useMenuDismiss()
  const [about, setAbout] = useState(false), [checks, setChecks] = useState(() => device.get('updateChecks', true)), dialogs = useDialogs(), toast = useToast()
  const updates = useUpdates(checks, (on) => { setChecks(on); device.set('updateChecks', on) }, toast.notify, dialogs.confirm)
  const [clusters, setClusters] = useState<Cluster[]>([]), [settings, setSettings] = useState<S | null>(null), [view, setView] = useState<View>('home'), [cur, setCur] = useState(''), [form, setForm] = useState<Cluster | 'new' | null>(null), [gone, setGone] = useState<Cluster | null>(null), [notes, setNotes] = useState<string[]>([]), [err, setErr] = useState('')
  const [work, setWork] = useState<Work>({ console: {}, query: {}, saved: [] }), ready = useRef(false), [side, setSide] = useState(false), [dist, setDist] = useState<Record<string, string>>({})
  const [confirm, setConfirm] = useState<{ c: Confirm; done: (s: string | null) => void } | null>(null), [approvals, setApprovals] = useState<Approval[]>([])
  const load = () => call<{ clusters: Cluster[]; settings: S; problems: string[] }>('start').then((r) => { setClusters(r.clusters); setSettings(r.settings); setNotes((n) => [...new Set([...n, ...r.problems])]); return r }, (e) => { setErr(text(e)); return null })
  useEffect(() => {
    void load().then((r) => { if (r?.settings.mcpOn) call('mcp.set', { on: true, port: r.settings.mcpPort }).catch((e) => setNotes((n) => [...n, text(e)])) })
    call<Work | null>('workspace.get').then((w) => { if (w?.saved) setWork(w); ready.current = true }, (e) => setNotes((n) => [...n, text(e)]))
    setAsker((c) => new Promise((done) => setConfirm({ c, done })))
    const look = () => void call<Approval[]>('approvals.list').then(setApprovals)
    look(); return onEvent((e) => { if (e.event === 'approvals') look() })
  }, [])
  useEffect(() => { if (!ready.current) return; const t = setTimeout(() => void call('workspace.save', { data: work }).catch((e) => setErr(text(e))), 200); return () => clearTimeout(t) }, [work])
  const latest = useRef(work); latest.current = work
  useEffect(() => { const f = () => { if (ready.current) void call('workspace.save', { data: latest.current }) }; addEventListener('pagehide', f); return () => removeEventListener('pagehide', f) }, [])
  useEffect(() => { if (settings) applyTheme(settings.theme as Theme) }, [settings?.theme])
  const c = clusters.find((x) => x.id === cur)
  useEffect(() => { if (c && !dist[c.id]) call<any>('overview', { cluster: c.id }).then((o) => setDist((d) => ({ ...d, [c.id]: o.distribution })), () => {}) }, [c?.id])
  const query = (c && work.query[c.id]) || fresh, setQuery = (q: Query) => c && setWork((w) => ({ ...w, query: { ...w.query, [c.id]: q } }))
  const remember = (q: Query) => setWork((w) => ({ ...w, history: [{ index: q.index, lang: q.lang, text: q.text }, ...(w.history ?? []).filter((h) => h.text !== q.text || h.index !== q.index || h.lang !== q.lang)].slice(0, 40) }))
  const replace = (q: Query) => { remember(query); setQuery({ ...q, drafts: { ...query.drafts, [query.lang]: query.text } }) }
  const nav: [View, string][] = [['overview', 'Overview'], ['search', 'Search'], ['indices', 'Indices'], ['console', 'Console'], ['more', 'More']]
  if (!settings) return <div className="boot"><Err>{err}</Err></div>
  const pages: Section[] = [...(c ? nav.map(([id, label]) => ({ id, label, icon: ICON[id] })) : []), { id: 'home', label: 'Clusters', icon: 'home' }, { id: 'activity', label: 'Activity', icon: 'history' }, { id: 'settings', label: 'Settings', icon: 'settings' }]
  return <><Shell sections={pages} active={view} onPick={(v) => setView(v as View)} onBrand={() => setView('home')}
    top={<>{clusters.length > 0 && <select aria-label="Cluster" value={cur} onChange={(e) => { setCur(e.target.value); if (['home', 'settings', 'activity'].includes(view)) setView('overview') }}><option value="" disabled>Choose a cluster</option>{clusters.map((x) => <option key={x.id} value={x.id}>{x.name}</option>)}</select>}
      {c && <Env env={c.env} />}<span className="k-grow" /><UpdateButton updates={updates} />{c && <button className={`k-btn ${side ? 'on' : 'ghost'}`} aria-pressed={side} onClick={() => setSide(!side)}>Assistant</button>}
      <details className="k-menu"><summary aria-label="Menu">☰</summary><div className="k-menuList">{updates.configured && <button onClick={() => void updates.checkNow()}>Check for updates…</button>}<button onClick={(e) => { e.currentTarget.closest('details')!.open = false; setAbout(true) }}>About Shardglass</button></div></details></>}
    status={<span>{c ? `${c.name}${c.readOnly ? ', read only' : ''}` : 'No cluster open'}</span>}
    work={<div className={`stage ${side && c ? 'with-side' : ''}`}><div className="pane"><UpdateNotice updates={updates} />{notes.map((n, i) => <p className="warn" key={i}>{n} <button className="link" onClick={() => setNotes(notes.filter((_, j) => j !== i))}>Dismiss</button></p>)}<Err>{err}</Err>
      {view === 'settings' ? <Settings settings={settings} onChange={() => void load()} /> : view === 'activity' ? <Activity /> : view === 'home' || !c ? <Home clusters={clusters} onOpen={(x) => { setCur(x.id); setView('overview') }} onAdd={() => setForm('new')} onEdit={setForm} onDelete={setGone} />
        : view === 'overview' ? <Overview c={c} /> : view === 'indices' ? <Indices c={c} onSearch={(i) => { replace({ ...fresh, index: i }); setView('search') }} /> : view === 'search' ? <Search c={c} query={query} onQuery={setQuery} history={work.history ?? []} onRan={remember} saved={work.saved} onSaved={(saved) => setWork({ ...work, saved })} distribution={dist[c.id]} />
          : view === 'console' ? <Console key={c.id} c={c} value={work.console[c.id] ?? 'GET /_cat/indices?v\n'} onChange={(t) => setWork((w) => ({ ...w, console: { ...w.console, [c.id]: t } }))} /> : <More c={c} os={dist[c.id] === 'opensearch'} />}</div>
    {side && c && <Assistant c={c} connections={settings.connections} onQuery={(q) => { replace(q); setView('search') }} onSettings={() => setView('settings')} onEdit={() => setForm(c)} />}</div>} />
    {about && <AboutDialog onClose={() => setAbout(false)} notify={toast.notify} />}{dialogs.node}{toast.node}
    {form && <ClusterForm cluster={form === 'new' ? undefined : form} onClose={() => setForm(null)} onDone={(n) => { setForm(null); if (n) setNotes([...notes, n]); void load() }} />}
    {gone && <Dialog title={`Remove ${gone.name}?`} onClose={() => setGone(null)}><p>Shardglass forgets this cluster and its password. Nothing on the cluster changes.</p><div className="actions"><span /><button onClick={() => setGone(null)}>Cancel</button><button className="danger" onClick={() => call('clusters.delete', { id: gone.id }).then(() => { if (cur === gone.id) { setCur(''); setView('home') } setGone(null); void load() })}>Remove</button></div></Dialog>}
    {confirm && <Ask {...confirm} onEnd={(s) => { confirm.done(s); setConfirm(null) }} />}
    {approvals[0] && <Approve key={approvals[0].id} a={approvals[0]} more={approvals.length - 1} />}</>
}
function Ask({ c, onEnd }: { c: Confirm; onEnd: (s: string | null) => void }) {
  const [t, set] = useState('')
  return <Dialog title={c.class === 'unknown' ? 'Send this request?' : c.class === 'destructive' ? 'This can’t be undone' : `Change ${c.name}?`} onClose={() => onEnd(null)}><p><code>{c.method} {c.path}</code></p><p>on <strong>{c.name}</strong> <Env env={c.env} /></p>{c.class === 'unknown' && <p>Shardglass doesn’t know this endpoint, so it can’t say what it changes.</p>}{c.typed && <label>Type the cluster’s name to go on<input data-focus value={t} onChange={(e) => set(e.target.value)} /></label>}<div className="actions"><span /><button onClick={() => onEnd(null)}>Cancel</button><button className="danger" disabled={c.typed && t !== c.name} onClick={() => onEnd(c.typed ? t : 'yes')}>Send</button></div></Dialog>
}
function Approve({ a, more }: { a: Approval; more: number }) {
  const [err, setErr] = useState(''), [armed, arm] = useState(false); useEffect(() => { const t = setTimeout(() => arm(true), 1000); return () => clearTimeout(t) }, []); let body = a.body; try { body = JSON.stringify(JSON.parse(a.body), null, 2) } catch { /* as it is */ }
  // reformatting must not change what is approved
  if (/\d{16,}/.test(a.body)) body = a.body
  const say = (yes: boolean) => call('approvals.answer', { id: a.id, yes }).catch((e) => setErr(text(e)))
  return <Dialog title={`${a.who} wants to make a change`} onClose={() => say(false)} wide><p>on <strong>{a.cluster}</strong> <Env env={a.env} /></p><pre>{a.method} {a.path}{body && `\n${body}`}</pre>{more > 0 && <p className="quiet">{more} more waiting</p>}<Err>{err}</Err><div className="actions"><span /><button data-focus onClick={() => say(false)}>Don’t allow</button><button className="main" disabled={!armed} onClick={() => say(true)}>Allow once</button></div></Dialog>
}
