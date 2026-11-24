import { useEffect, useRef, useState } from 'react'
import { ask, request, reason, type Cluster } from '../lib/api'
import { compact, csv, flat, num, parse, pretty, show } from '../lib/json'
import { DSL, idx, seg } from '../lib/console'
import { Dialog, Err, saveFile, Table, text, useLoad } from '../ui'
import { Editor } from '../Editor'
export type Lang = 'lucene' | 'dsl' | 'esql' | 'ppl' | 'sql'
export interface Query { index: string; lang: Lang; text: string; drafts?: Partial<Record<Lang, string>> }
interface Result { rows: any[]; cols: string[]; total: string; ms: number; next?: { from: number; body: any; path: string }; more?: boolean; aggs?: any; raw: string }
const starter: Record<Lang, string> = { lucene: '*', dsl: '{\n  "query": { "match_all": {} }\n}', esql: 'FROM logs-* | LIMIT 100', ppl: 'source=logs | head 100', sql: 'SELECT * FROM logs LIMIT 100' }
export function Search({ c, query, onQuery, saved, onSaved, history, onRan, distribution }: { c: Cluster; query: Query; onQuery: (q: Query) => void; saved: (Query & { name: string })[]; onSaved: (s: (Query & { name: string })[]) => void; distribution?: string; history: Query[]; onRan: (q: Query) => void }) {
  const [res, setRes] = useState<Result | null>(null), [err, setErr] = useState(''), [busy, setBusy] = useState(false), [doc, setDoc] = useState<any>(null), [size, setSize] = useState(50), [tab, setTab] = useState('rows'), [name, setName] = useState<string | null>(null)
  const run = useRef(0), os = distribution === 'opensearch'
  useEffect(() => { run.current++; setRes(null); setErr(''); setBusy(false) }, [c.id])
  const info = useLoad(c.id, async () => { const r = await request(c.id, 'GET', '/_cat/indices?format=json&h=index&s=index'); return r && r.status < 400 ? (JSON.parse(r.body) as any[]).map((x) => x.index as string).filter((x) => !x.startsWith('.')) : [] })
  const fields = useLoad(`${c.id} ${query.index}`, async () => { if (!query.index) return []; const r = await request(c.id, 'GET', `/${idx(query.index)}/_field_caps?fields=*&ignore_unavailable=true`); return r && r.status < 400 ? Object.keys(JSON.parse(r.body).fields).filter((x) => !x.startsWith('_')) : [] })
  async function go(more = false) {
    const mine = ++run.current; setBusy(true); setErr(''); if (!more) onRan(query)
    try {
      let next: Result
      if (more || query.lang === 'lucene' || query.lang === 'dsl') {
        // paging repeats the search that gave the first rows, not what is typed now
        const b: any = more ? { ...res!.next!.body, from: res!.next!.from } : query.lang === 'dsl' ? parse(query.text) : { query: { query_string: { query: query.text.trim() || '*' } } }
        b.size ??= size; b.track_total_hits ??= true
        const path = more ? res!.next!.path : (query.index ? `/${idx(query.index)}/_search` : '/_search') + '?preference=shardglass'
        const start = num(b.from), step = num(b.size), paged = !b.search_after && step > 0 && b.collapse === undefined
        const r = (await request(c.id, 'POST', path, compact(b)))!
        if (r.status >= 400) throw reason(r)
        const v = parse(r.body), hits = v.hits?.hits ?? []
        const rows = hits.map((h: any) => ({ _hit: h, _index: h._index, _id: h._id, ...flat(h._source ?? {}) }))
        const all = more && res ? [...res.rows, ...rows] : rows
        const t = v.hits?.total, n = t === undefined ? `${all.length}` : typeof t === 'object' && 'relation' in t ? `${t.relation === 'gte' ? 'at least ' : ''}${num(t.value).toLocaleString()}` : num(t).toLocaleString()
        const bad = num(v._shards?.failed)
        next = { rows: all, cols: ['_index', '_id', ...new Set<string>(all.flatMap((x: any) => Object.keys(x).filter((k) => !['_hit', '_index', '_id'].includes(k))))], total: n, ms: num(v.took), next: paged && hits.length === step && start + 2 * step <= 10000 ? { from: start + step, body: b, path } : undefined, more: paged && hits.length === step && start + 2 * step > 10000, aggs: v.aggregations, raw: pretty(v) }
        if (bad && mine === run.current) setErr(`${bad} shards failed, so these results are incomplete.`)
      } else {
        const path = query.lang === 'esql' ? '/_query' : query.lang === 'ppl' ? '/_plugins/_ppl' : os ? '/_plugins/_sql' : '/_sql?format=json'
        const r = await request(c.id, 'POST', path, JSON.stringify({ query: query.text })); if (!r) return; if (r.status >= 400) throw reason(r)
        const v = parse(r.body), cols = (v.columns ?? v.schema ?? []).map((x: any, i: number, a: any[]) => a.findIndex((y) => y.name === x.name) < i ? `${x.name} (${i + 1})` : x.name) as string[]
        const rows = (v.values ?? v.rows ?? v.datarows ?? []).map((x: any[]) => Object.fromEntries(cols.map((k, i) => [k, x[i]])))
        next = { rows, cols, total: `${rows.length}${v.cursor ? ' or more (the first page)' : ''}`, ms: r.ms, raw: pretty(v) }
      }
      if (mine === run.current) { setRes(next); if (!more) setTab(next.rows.length || !next.aggs ? 'rows' : 'aggs') }
    } catch (e) { if (mine === run.current) setErr(text(e)) } finally { if (mine === run.current) setBusy(false) }
  }
  const langs: [Lang, string][] = [['lucene', 'Simple'], ['dsl', 'Query DSL'], ...(os ? [['ppl', 'PPL'] as [Lang, string]] : [['esql', 'ES|QL'] as [Lang, string]]), ['sql', 'SQL']]
  return <section className="search"><header className="top"><h1>Search</h1>
    <select aria-label="Saved searches" value="" onChange={(e) => { const s = saved[Number(e.target.value)]; if (s) onQuery({ index: s.index, lang: s.lang, text: s.text, drafts: { ...query.drafts, [query.lang]: query.text } }) }}><option value="">Saved searches</option>{saved.map((s, i) => <option key={i} value={i}>{s.name}</option>)}</select><select aria-label="History" value="" onChange={(e) => { const s = history[Number(e.target.value)]; if (s) onQuery({ ...s, drafts: query.drafts }) }}><option value="">History</option>{history.map((s, i) => <option key={i} value={i}>{`${s.index} ${s.text.replace(/\s+/g, ' ')}`.slice(0, 70)}</option>)}</select><button onClick={() => setName('')}>Save</button></header>
    <div className="row wrap">{(query.lang === 'dsl' || query.lang === 'lucene') && <input className="mono" aria-label="Index" list="indices" placeholder="All indices" value={query.index} onChange={(e) => onQuery({ ...query, index: e.target.value })} />}<datalist id="indices">{info.data?.map((x) => <option key={x} value={x} />)}</datalist>
      <div className="tabs" role="tablist">{langs.map(([k, t]) => <button key={k} role="tab" aria-selected={query.lang === k} onClick={() => onQuery({ ...query, lang: k, text: query.lang === k ? query.text : query.drafts?.[k] ?? starter[k], drafts: { ...query.drafts, [query.lang]: query.text } })}>{t}</button>)}</div>
      <label className="inline">Rows<select value={size} onChange={(e) => setSize(Number(e.target.value))}>{[20, 50, 200, 1000].map((x) => <option key={x}>{x}</option>)}</select></label><button className="main" disabled={busy} onClick={() => go()}>{busy ? 'Running…' : 'Run'}</button></div>
    <div className={query.lang === 'lucene' ? 'short' : 'mid'}><Editor key={query.lang} plain={query.lang !== 'dsl'} label="Query" value={query.text} onChange={(t) => onQuery({ ...query, text: t })} onRun={() => go()} words={[...(fields.data ?? []), ...(query.lang === 'dsl' ? DSL : info.data ?? [])]} /></div>
    <Err>{err}</Err>
    {res && <><div className="row wrap"><span className="quiet">{res.total} found · {res.rows.length} shown · {res.ms} ms</span><div className="tabs" role="tablist">{['rows', ...(res.aggs ? ['aggs'] : []), 'raw'].map((t) => <button key={t} role="tab" aria-selected={tab === t} onClick={() => setTab(t)}>{{ rows: 'Rows', aggs: 'Aggregations', raw: 'Response' }[t]}</button>)}</div><button onClick={() => saveFile('results.csv', csv(res.cols, res.rows), 'text/csv')}>CSV</button><button onClick={() => saveFile('results.json', pretty(res.rows.map((r) => r._hit ? { _index: r._index, _id: r._id, _source: r._hit._source } : r)), 'application/json')}>JSON</button></div>
      {tab === 'rows' ? <Table rows={res.rows.map((r, i) => ({ ...r, __n: i }))} id={(r) => String(r.__n)} empty="Nothing matches." onRow={res.rows[0]?._hit ? (r) => setDoc(r._hit) : undefined} cols={res.cols.slice(0, 60).map((k) => ({ key: k, label: k, render: (r) => <span className="cell">{show(r[k])}</span> }))} /> : <div className="tall"><Editor key={tab + res.raw.length} label="Response" value={tab === 'aggs' ? pretty(res.aggs) : res.raw} /></div>}
      {res.cols.length > 60 && tab === 'rows' && <p className="quiet">60 of {res.cols.length} columns shown. Exports have them all.</p>}
      {res.more && <p className="quiet">Pages stop at 10,000 rows. Narrow the search to see others.</p>}{res.next && <button disabled={busy} onClick={() => go(true)}>Load more</button>}</>}
    {doc && <Doc c={c} hit={doc} onClose={(changed) => { setDoc(null); if (changed) setTimeout(() => go(), 1100) }} />}
    {name !== null && <Dialog title="Save this search" onClose={() => setName(null)}><label>Name<input value={name} onChange={(e) => setName(e.target.value)} /></label><div className="actions"><span /><button onClick={() => setName(null)}>Cancel</button><button className="main" disabled={!name.trim()} onClick={() => { onSaved([...saved.filter((s) => s.name !== name.trim()), { ...query, name: name.trim() }]); setName(null) }}>Save</button></div></Dialog>}</section>
}
function Doc({ c, hit, onClose }: { c: Cluster; hit: any; onClose: (changed: boolean) => void }) {
  const at = `/${seg(hit._index)}/_doc/${seg(hit._id)}`
  // a search can return part of a document; editing needs all of it, as it is now
  const q = hit._routing ? `?routing=${seg(hit._routing)}` : ''
  const l = useLoad(at, async () => parse((await ask(c.id, 'GET', at + q))!.body))
  const [edit, setEdit] = useState<string | null>(null), [err, setErr] = useState('')
  // what comes back may not be the whole document; saving it would drop the rest
  const part = useLoad('m' + hit._index, async () => { const r = await request(c.id, 'GET', `/${seg(hit._index)}/_mapping`); if (!r || r.status >= 400) return 'The mapping couldn’t be read, so it isn’t known whether this is the whole document.'; const m: any = Object.values(JSON.parse(r.body))[0]; const s = m?.mappings?._source ?? {}; return s.enabled === false || s.mode === 'synthetic' || s.excludes?.length || s.includes?.length ? 'This index doesn’t keep whole documents, so editing here would lose data.' : /"type":\s*"(dense_vector|sparse_vector|rank_vectors|semantic_text)"/.test(r.body) ? 'This index has vectors, which the server may leave out. Editing here could lose them.' : '' })
  const [leave, setLeave] = useState(false), dirty = edit !== null, close = () => { if (dirty && edit !== orig && !leave) { setLeave(true); setErr('Your changes aren’t saved. Close again to drop them.') } else onClose(false) }
  const d = l.data, orig = d ? pretty(d._source ?? {}) : '', guard = d ? `?if_seq_no=${show(d._seq_no)}&if_primary_term=${show(d._primary_term)}${q ? '&' + q.slice(1) : ''}` : ''
  const fail = (e: unknown) => setErr(/version_conflict|409/.test(text(e)) ? 'Someone changed this document since you opened it. Close it and open it again.' : text(e))
  return <Dialog title={hit._id} onClose={close} wide><p className="quiet mono">{hit._index}</p><Err>{err || l.err}</Err>{part.data && <p className="warn">{part.data}</p>}<div className="tall">{d && <Editor label="Document" value={edit ?? orig} onChange={part.data === '' ? setEdit : undefined} key={String(part.data)} />}</div>
    <div className="actions"><button className="danger" disabled={!d} onClick={() => ask(c.id, 'DELETE', at + guard).then((r) => r && onClose(true), fail)}>Delete</button><span /><button onClick={close}>Close</button><button className="main" disabled={!d || part.data !== '' || edit === null || edit === orig} onClick={() => { let body: string; try { body = compact(parse(edit!)) } catch (e) { return setErr(text(e)) } ask(c.id, 'PUT', at + guard, body).then((r) => r && onClose(true), fail) }}>Save</button></div></Dialog>
}
