import { useEffect, useRef, useState, type ReactNode } from 'react'
import { call } from './lib/api'
export const text = (e: unknown) => (e instanceof Error ? e.message : String(e))
/** Loads on mount and when `key` changes; a late answer for an old key is dropped. */
export function useLoad<T>(key: string, f: () => Promise<T>) {
  const [s, set] = useState<{ data?: T; err?: string; busy: boolean }>({ busy: true }); const [n, again] = useState(0); const last = useRef(key)
  useEffect(() => {
    let live = true
    set((x) => ({ busy: true, data: last.current === key ? x.data : undefined })); last.current = key
    f().then((data) => live && set({ data, busy: false }), (e) => live && set({ err: text(e), busy: false }))
    return () => { live = false }
  }, [key, n])
  return { ...s, reload: () => again((x) => x + 1) }
}
export function Dialog({ title, onClose, children, wide }: { title: string; onClose: () => void; children: ReactNode; wide?: boolean }) {
  const ref = useRef<HTMLDialogElement>(null)
  useEffect(() => { ref.current?.showModal() }, [])
  return <dialog ref={ref} className={wide ? 'wide' : ''} aria-label={title} onCancel={(e) => { e.preventDefault(); onClose() }}><h2>{title}</h2>{children}</dialog>
}
export const Err = ({ children }: { children?: ReactNode }) => children ? <p className="err" role="alert">{children}</p> : null
export const Env = ({ env }: { env: string }) => <span className={`env ${env}`}>{{ local: 'Local', dev: 'Dev', qa: 'QA', prod: 'Production' }[env]}</span>
export const Health = ({ s }: { s?: string }) => <span className={`health ${s ?? 'off'}`}><i />{s ?? 'unreachable'}</span>
export async function copy(s: string) { await navigator.clipboard.writeText(s) }
export async function saveFile(name: string, body: string, type: string) {
  if ('__TAURI_INTERNALS__' in window) { await call('file.save', { name, body }); return }
  const a = document.createElement('a'); a.href = URL.createObjectURL(new Blob([body], { type })); a.download = name; a.click(); URL.revokeObjectURL(a.href)
}
export interface Col { key: string; label: string; num?: boolean; render?: (r: any) => ReactNode }
export function Table({ cols, rows, id, onRow, empty }: { cols: Col[]; rows: any[]; id: (r: any) => string; onRow?: (r: any) => void; empty: string }) {
  const [sort, setSort] = useState<[string, number] | null>(null); const [limit, setLimit] = useState(200)
  const sorted = sort ? [...rows].sort((a, b) => { const [k, d] = sort; const c = cols.find((x) => x.key === k); return d * (c?.num ? Number(a[k] ?? 0) - Number(b[k] ?? 0) : String(a[k] ?? '').localeCompare(String(b[k] ?? ''))) }) : rows
  if (!rows.length) return <p className="quiet">{empty}</p>
  return <div className="tablebox"><table><thead><tr>{cols.map((c) => <th key={c.key} className={c.num ? 'num' : ''} aria-sort={sort?.[0] === c.key ? (sort[1] > 0 ? 'ascending' : 'descending') : undefined}><button onClick={() => setSort([c.key, sort?.[0] === c.key ? -sort[1] : 1])}>{c.label}{sort?.[0] === c.key ? (sort[1] > 0 ? ' ↑' : ' ↓') : ''}</button></th>)}</tr></thead>
    <tbody>{sorted.slice(0, limit).map((r) => <tr key={id(r)} className={onRow ? 'go' : ''} onClick={onRow && (() => onRow(r))}>{cols.map((c, i) => <td key={c.key} className={c.num ? 'num' : ''}>{onRow && i === 0 ? <button className="link" onClick={(e) => { e.stopPropagation(); onRow(r) }}>{c.render ? c.render(r) : r[c.key]}</button> : c.render ? c.render(r) : r[c.key]}</td>)}</tr>)}</tbody></table>
    {rows.length > limit && <button onClick={() => setLimit(limit + 500)}>Show more ({rows.length - limit} left)</button>}</div>
}
