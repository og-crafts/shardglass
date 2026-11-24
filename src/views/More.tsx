import { useState } from 'react'
import { ask, type Cluster } from '../lib/api'
import { parse, pretty } from '../lib/json'
import { Err, useLoad } from '../ui'
import { Editor } from '../Editor'
export function More({ c, os }: { c: Cluster; os: boolean }) {
  const tabs: [string, string][] = [['/_cat/shards?v&s=state,index', 'Shards'], ['/_index_template', 'Templates'], [os ? '/_plugins/_ism/policies' : '/_ilm/policy', 'Lifecycle'], ['/_ingest/pipeline', 'Pipelines'], ['/_snapshot', 'Snapshots'], ['/_tasks?detailed', 'Tasks'], ['/_cluster/settings', 'Cluster settings']]
  const [tab, setTab] = useState(tabs[0][0])
  const l = useLoad(c.id + tab, async () => { const b = (await ask(c.id, 'GET', tab))!.body; try { return pretty(parse(b)) } catch { return b } })
  return <section className="more"><header className="top"><h1>More</h1><button onClick={l.reload}>Refresh</button></header><div className="tabs" role="tablist">{tabs.map(([k, t]) => <button key={k} role="tab" aria-selected={tab === k} onClick={() => setTab(k)}>{t}</button>)}</div><Err>{l.err}</Err><div className="fill">{l.data !== undefined && <Editor key={tab} plain={tab.startsWith('/_cat')} label="Details" value={l.data} />}</div></section>
}
