import { call, request, type Cluster } from '../lib/api'
import { bytes, num, parse } from '../lib/json'
import { Env, Err, Health, Table, useLoad } from '../ui'
export function Home({ clusters, onOpen, onEdit, onAdd, onDelete }: { clusters: Cluster[]; onOpen: (c: Cluster) => void; onEdit: (c: Cluster) => void; onAdd: () => void; onDelete: (c: Cluster) => void }) {
  return <section><header className="top"><h1>Clusters</h1><button className="main" onClick={onAdd}>Add a cluster</button></header>
    {!clusters.length && <p className="quiet">No clusters yet. Add one to see its health, search it and look after its indices.</p>}
    <div className="cards">{clusters.map((c) => <Card key={c.id} c={c} onOpen={onOpen} onEdit={onEdit} onDelete={onDelete} />)}</div></section>
}
function Card({ c, onOpen, onEdit, onDelete }: any) {
  const l = useLoad(JSON.stringify(c), () => call<any>('overview', { cluster: c.id })); const h = l.data?.health
  return <article className="card"><div className="row"><button className="link name" onClick={() => onOpen(c)}>{c.name}</button><Env env={c.env} /></div>
    <p className="quiet mono">{c.url}</p>
    {l.busy ? <p className="quiet">Checking…</p> : <><Health s={h?.status} />{l.err ? <Err>{l.err}</Err> : <><p>{l.data.distribution} {l.data.version} · {h ? `${h.number_of_nodes} node${h.number_of_nodes === 1 ? '' : 's'}` : l.data.healthError}</p>{h && <ShardBar h={h} />}<p className="quiet">{l.data.indices ?? '?'} indices · {Number(l.data.docs ?? 0).toLocaleString()} documents · {bytes(Number(l.data.bytes ?? 0))}</p></>}</>}
    <div className="row end"><button onClick={l.reload}>Refresh</button><button onClick={() => onEdit(c)}>Edit</button><button onClick={() => onDelete(c)}>Remove</button></div></article>
}
export function ShardBar({ h }: { h: any }) {
  const parts = [['ok', h.active_shards, 'active'], ['mid', h.relocating_shards + h.initializing_shards, 'moving'], ['bad', h.unassigned_shards, 'unassigned']] as const
  return <div className="shards" role="img" aria-label={parts.map((p) => `${p[1]} ${p[2]}`).join(', ')}>{parts.filter((p) => p[1]).map((p) => <i key={p[0]} className={p[0]} style={{ flex: p[1] }} title={`${p[1]} ${p[2]} shards`} />)}</div>
}
export function Overview({ c }: { c: Cluster }) {
  const o = useLoad(c.id, () => call<any>('overview', { cluster: c.id })), d = useLoad(c.id, () => call<any>('diagnose', { cluster: c.id }))
  const n = useLoad(c.id, async () => { const r = await request(c.id, 'GET', '/_nodes/stats/jvm,fs,os,indices'); return r && r.status < 400 ? Object.values<any>(parse(r.body).nodes ?? {}).map((x) => ({ name: x.name, roles: (x.roles ?? []).join(', '), heap: num(x.jvm?.mem?.heap_used_percent), cpu: num(x.os?.cpu?.percent), disk: num(x.fs?.total?.total_in_bytes) ? Math.round(100 * (1 - num(x.fs.total.available_in_bytes) / num(x.fs.total.total_in_bytes))) : 0, docs: num(x.indices?.docs?.count) })) : [] })
  const h = o.data?.health
  return <section><header className="top"><h1>{c.name} <Env env={c.env} /></h1><button onClick={() => { o.reload(); d.reload(); n.reload() }}>Refresh</button></header><Err>{o.err}</Err>
    {h && <div className="panel"><Health s={h.status} /> <span className="quiet">{o.data.distribution} {o.data.version} · {h.number_of_nodes} nodes · {h.active_shards} active shards · {h.unassigned_shards} unassigned</span><ShardBar h={h} /></div>}
    <h2>What needs attention</h2>{d.busy && !d.data ? <p className="quiet">Checking…</p> : <Err>{d.err}</Err>}
    {d.data && (d.data.findings.length ? <ul className="findings">{d.data.findings.map((f: any, i: number) => <li key={i} className={f.level}><strong>{f.title}</strong><span>{f.why}</span></li>)}</ul> : !d.data.notChecked.length && <p className="good">Nothing found.</p>)}
    {d.data?.notChecked.length > 0 && <p className="warn">Not checked: {d.data.notChecked.join('; ')}</p>}
    <h2>Nodes</h2><Table rows={n.data ?? []} id={(r) => r.name} empty={n.busy ? 'Loading…' : 'No node details.'} cols={[{ key: 'name', label: 'Node' }, { key: 'roles', label: 'Roles' }, { key: 'heap', label: 'Heap %', num: true }, { key: 'cpu', label: 'CPU %', num: true }, { key: 'disk', label: 'Disk %', num: true }, { key: 'docs', label: 'Documents', num: true, render: (r) => r.docs.toLocaleString() }]} /></section>
}
