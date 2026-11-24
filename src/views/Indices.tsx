import { useState } from 'react'
import { ask, type Cluster } from '../lib/api'
import { bytes, parse, pretty } from '../lib/json'
import { seg } from '../lib/console'
import { Dialog, Err, Health, Table, text, useLoad } from '../ui'
import { Editor } from '../Editor'
export function Indices({ c, onSearch }: { c: Cluster; onSearch: (i: string) => void }) {
  const [filter, setFilter] = useState(''), [system, setSystem] = useState(false), [open, setOpen] = useState<any>(null), [add, setAdd] = useState(false)
  const l = useLoad(c.id, async () => JSON.parse((await ask(c.id, 'GET', '/_cat/indices?format=json&bytes=b&expand_wildcards=open,closed,hidden&s=index'))!.body) as any[])
  const words = filter.toLowerCase().split(/\s+/).filter(Boolean)
  const rows = (l.data ?? []).filter((r) => (system || !r.index.startsWith('.')) && words.every((w) => r.index.toLowerCase().includes(w)))
  return <section><header className="top"><h1>Indices</h1><input aria-label="Filter" placeholder="Filter" value={filter} onChange={(e) => setFilter(e.target.value)} /><label className="check"><input type="checkbox" checked={system} onChange={(e) => setSystem(e.target.checked)} />System</label><button onClick={l.reload}>Refresh</button><button className="main" onClick={() => setAdd(true)}>Create</button></header><Err>{l.err}</Err>
    <Table rows={rows} id={(r) => r.index} onRow={setOpen} empty={l.busy ? 'Loading…' : 'No indices match.'} cols={[{ key: 'index', label: 'Index' }, { key: 'health', label: 'Health', render: (r) => r.status === 'close' ? <span className="quiet">closed</span> : <Health s={r.health} /> }, { key: 'docs.count', label: 'Documents', num: true, render: (r) => Number(r['docs.count'] ?? 0).toLocaleString() }, { key: 'store.size', label: 'Size', num: true, render: (r) => bytes(Number(r['store.size'] ?? 0)) }, { key: 'pri', label: 'Primaries', num: true }, { key: 'rep', label: 'Replicas', num: true }]} />
    {open && <Details c={c} r={open} onSearch={onSearch} onClose={(changed) => { setOpen(null); if (changed) l.reload() }} />}
    {add && <Create c={c} onClose={(x) => { setAdd(false); if (x) l.reload() }} />}</section>
}
function Create({ c, onClose }: { c: Cluster; onClose: (changed: boolean) => void }) {
  const [name, setName] = useState(''), [body, setBody] = useState('{\n  "settings": { "number_of_shards": 1, "number_of_replicas": 0 },\n  "mappings": { "properties": {} }\n}'), [err, setErr] = useState('')
  return <Dialog title="Create an index" onClose={() => onClose(false)} wide><label>Name<input value={name} onChange={(e) => setName(e.target.value)} /></label><div className="tall"><Editor label="Settings and mappings" value={body} onChange={setBody} /></div><Err>{err}</Err><div className="actions"><span /><button onClick={() => onClose(false)}>Cancel</button><button className="main" disabled={!name.trim()} onClick={() => { ask(c.id, 'PUT', `/${seg(name.trim())}`, body).then((r) => r && onClose(true), (e) => setErr(text(e))) }}>Create</button></div></Dialog>
}
function Details({ c, r, onClose, onSearch }: { c: Cluster; r: any; onClose: (changed: boolean) => void; onSearch: (i: string) => void }) {
  const i = `/${seg(r.index)}`, [tab, setTab] = useState('_mapping'), [err, setErr] = useState(''), [note, setNote] = useState(''), [changed, setChanged] = useState(false), [alias, setAlias] = useState('')
  const l = useLoad(i + tab, async () => pretty(parse((await ask(c.id, 'GET', tab === 'info' ? `${i}/_stats` : `${i}/${tab}`))!.body)))
  const act = (m: string, p: string, done: string, close = false, body?: string) => { setErr(''); setNote(''); ask(c.id, m, p, body).then((x) => { if (!x) return; if (close) return onClose(true); setChanged(true); setNote(done); l.reload() }, (e) => setErr(text(e))) }
  const al = (a: string) => act('POST', '/_aliases', `Alias ${a === 'add' ? 'added' : 'removed'}.`, false, JSON.stringify({ actions: [{ [a]: { index: r.index, alias: alias.trim() } }] }))
  return <Dialog title={r.index} onClose={() => onClose(changed)} wide>
    <div className="row wrap"><button onClick={() => onSearch(r.index)}>Search</button><button onClick={() => act('POST', `${i}/_refresh`, 'Refreshed.')}>Refresh</button><button onClick={() => act('POST', `${i}/_flush`, 'Flushed.')}>Flush</button><button onClick={() => act('POST', `${i}/_cache/clear`, 'Cache cleared.')}>Clear cache</button><button onClick={() => act('POST', `${i}/_forcemerge?max_num_segments=1`, 'Merged.')}>Force merge</button>{r.status === 'close' ? <button onClick={() => act('POST', `${i}/_open`, 'Opened.', true)}>Open</button> : <button onClick={() => act('POST', `${i}/_close`, 'Closed.', true)}>Close</button>}<button className="danger" onClick={() => act('DELETE', i, '', true)}>Delete</button></div>
    <div className="row"><input aria-label="Alias" placeholder="Alias" value={alias} onChange={(e) => setAlias(e.target.value)} /><button disabled={!alias.trim()} onClick={() => al('add')}>Add alias</button><button disabled={!alias.trim()} onClick={() => al('remove')}>Remove alias</button></div>
    <div className="tabs" role="tablist">{[['_mapping', 'Mappings'], ['_settings', 'Settings'], ['_alias', 'Aliases'], ['info', 'Statistics']].map(([k, t]) => <button key={k} role="tab" aria-selected={tab === k} onClick={() => setTab(k)}>{t}</button>)}</div>
    <Err>{err || l.err}</Err>{note && <p className="good" role="status">{note}</p>}<div className="tall">{l.data !== undefined && <Editor key={tab} label={tab} value={l.data} />}</div><div className="actions"><span /><button onClick={() => onClose(changed)}>Done</button></div></Dialog>
}
