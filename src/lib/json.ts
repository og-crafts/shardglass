import { parse as lp, stringify as ls, isLosslessNumber } from 'lossless-json'
/** Numbers keep every digit (they come back as LosslessNumber). */
export const parse = (s: string): any => lp(s)
export const pretty = (v: unknown): string => ls(v, null, 2) ?? ''
export const compact = (v: unknown): string => ls(v) ?? ''
export const num = (v: any): number => Number(isLosslessNumber(v) ? v.value : v ?? 0)
export function show(v: any): string {
  if (v === null || v === undefined) return ''
  if (isLosslessNumber(v)) return v.value
  return typeof v === 'object' ? compact(v) : String(v)
}
/** One row per document: nested objects become dotted columns, arrays stay whole. */
export function flat(o: any, at = '', out: Record<string, any> = {}): Record<string, any> {
  for (const [k, v] of Object.entries(o ?? {})) {
    const p = at ? `${at}.${k}` : k
    if (v && typeof v === 'object' && !Array.isArray(v) && !isLosslessNumber(v)) flat(v, p, out); else out[p] = v
  }
  return out
}
/** Spreadsheets run cells that start with these as formulas. */
export function csv(cols: string[], rows: Record<string, any>[]): string {
  const cell = (s: string, text: boolean) => { if (text && /^[=+\-@\t\r]/.test(s)) s = `'${s}`; return /[",\n\r]/.test(s) ? `"${s.replace(/"/g, '""')}"` : s }
  return [cols.map((c) => cell(c, true)), ...rows.map((r) => cols.map((c) => cell(show(r[c]), typeof r[c] === 'string')))].map((l) => l.join(',')).join('\r\n')
}
export function bytes(n: number): string { const u = ['B', 'KB', 'MB', 'GB', 'TB']; let i = 0; while (n >= 1000 && i < 4) { n /= 1000; i++ } return `${n >= 100 || i === 0 ? Math.round(n) : n.toFixed(1)} ${u[i]}` }
