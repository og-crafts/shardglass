export interface Req { method: string; path: string; body: string; from: number; to: number }
const START = /^\s*(GET|POST|PUT|DELETE|HEAD)\s+(\S+)\s*$/i
/** Requests in a console text: a "METHOD path" line, then its body up to the next one. Lines starting with # or // are notes. */
export function requests(text: string): Req[] {
  const out: Req[] = []
  let pos = 0, cur: Req | null = null, inText = false
  for (const line of text.split('\n')) {
    const end = pos + line.length
    const m = !inText && START.exec(line)
    if (m) { cur = { method: m[1].toUpperCase(), path: m[2].startsWith('/') ? m[2] : `/${m[2]}`, body: '', from: pos, to: end }; out.push(cur) }
    else if (cur && (inText || !/^\s*(#|\/\/)/.test(line))) { cur.body += line + '\n'; if (line.trim()) cur.to = end }
    // """ blocks can hold anything, including lines that look like requests
    if (cur && !m && (inText || !/^\s*(#|\/\/)/.test(line)) && (line.split('"""').length - 1) % 2) inText = !inText
    pos = end + 1
  }
  for (const r of out) r.body = triple(r.body.trim())
  return out
}
const triple = (s: string) => s.replace(/"""([\s\S]*?)"""/g, (_, t: string) => JSON.stringify(t.replace(/^\n/, '')))
export const requestAt = (text: string, pos: number) => requests(text).find((r) => pos >= r.from && pos <= r.to) ?? null
const q = (s: string) => `'${s.replace(/'/g, `'\\''`)}'`
/** No credentials: the person adds their own. */
export const curl = (url: string, r: Pick<Req, 'method' | 'path' | 'body'>) => `curl -X ${r.method} ${q(url + r.path)}` + (r.body ? ` \\\n  -H 'Content-Type: application/${/_(bulk|msearch)(\?|$)/.test(r.path) ? 'x-ndjson' : 'json'}' \\\n  --data-binary ${q(r.body)}` : '')
export const seg = (s: string) => encodeURIComponent(s)
/** Index names and patterns in a path; commas and * keep their meaning. */
export const idx = (s: string) => s.split(',').map((x) => seg(x.trim()).replace(/%2A/g, '*')).join(',')
export const PATHS = ['_search', '_count', '_mapping', '_settings', '_doc', '_bulk', '_refresh', '_analyze', '_validate/query', '_field_caps', '_stats', '_segments', '_cat/indices?v', '_cat/shards?v', '_cat/nodes?v', '_cat/allocation?v', '_cat/health?v', '_cat/aliases?v', '_cluster/health', '_cluster/settings', '_cluster/state', '_cluster/allocation/explain', '_nodes/stats', '_nodes/hot_threads', '_tasks', '_aliases', '_index_template', '_component_template', '_ilm/policy', '_ingest/pipeline', '_snapshot', '_reindex', '_update_by_query', '_delete_by_query', '_query', '_sql', '_msearch']
export const DSL = ['query', 'bool', 'must', 'must_not', 'should', 'filter', 'minimum_should_match', 'match', 'match_phrase', 'multi_match', 'match_all', 'term', 'terms', 'range', 'exists', 'prefix', 'wildcard', 'regexp', 'ids', 'nested', 'query_string', 'gte', 'lte', 'gt', 'lt', 'aggs', 'field', 'size', 'from', 'sort', 'order', '_source', 'fields', 'highlight', 'track_total_hits', 'search_after', 'date_histogram', 'calendar_interval', 'fixed_interval', 'avg', 'sum', 'min', 'max', 'cardinality', 'percentiles', 'top_hits', 'filters', 'histogram', 'interval', 'knn']
