import { useState } from 'react'
import { call, type Cluster, type Secret } from '../lib/api'
import { Dialog, Err, text } from '../ui'
const blank: Cluster = { id: '', name: '', url: 'http://localhost:9200', env: 'local', auth: 'none', username: '', insecure: false, caPem: '', proxy: '', timeoutS: 30, readOnly: false, ai: { access: 'off', allow: [], mask: [], shareValues: false } }
const none: Secret = { password: '', apiKey: '', token: '', clientCert: '', clientKey: '' }
const list = (s: string) => s.split(/[\n,]/).map((x) => x.trim()).filter(Boolean)
export function ClusterForm({ cluster, onDone, onClose }: { cluster?: Cluster; onDone: (note?: string) => void; onClose: () => void }) {
  const [c, set] = useState(cluster ?? blank), [s, setS] = useState(none), [touched, setTouched] = useState(false), [err, setErr] = useState(''), [ok, setOk] = useState(''), [busy, setBusy] = useState(false)
  const [allow, setAllow] = useState(c.ai.allow.join('\n')), [mask, setMask] = useState(c.ai.mask.join('\n'))
  const up = (x: Partial<Cluster>) => set({ ...c, ...x }), upS = (x: Partial<Secret>) => { setS({ ...s, ...x }); setTouched(true) }
  const full = () => ({ ...c, ai: { ...c.ai, allow: list(allow), mask: list(mask) } })
  const secret = () => (!cluster || Object.values(s).some(Boolean) ? s : null)
  const run = (f: () => Promise<void>) => { setErr(''); setOk(''); setBusy(true); f().catch((e) => setErr(text(e))).finally(() => setBusy(false)) }
  const keep = cluster ? 'Saved. Type to replace it.' : ''
  const open = /^http:\/\/(?!localhost|127\.|\[::1\])/i.test(c.url)
  return <Dialog title={cluster ? `Edit ${cluster.name}` : 'Add a cluster'} onClose={onClose} wide><form onSubmit={(e) => { e.preventDefault(); run(async () => { const r = await call<{ secretKept: boolean | null }>('clusters.save', { cluster: full(), secret: secret() }); onDone(r.secretKept === false && c.auth !== 'none' ? 'No system keychain was found, so the password is kept only until Shardglass closes.' : undefined) }) }}>
    <div className="grid2"><label>Name<input required value={c.name} onChange={(e) => up({ name: e.target.value })} /></label>
      <label>Environment<select value={c.env} onChange={(e) => up({ env: e.target.value as Cluster['env'] })}><option value="local">Local</option><option value="dev">Dev</option><option value="qa">QA</option><option value="prod">Production</option></select></label></div>
    <label>Address<input required value={c.url} spellCheck={false} onChange={(e) => up({ url: e.target.value })} /></label>
    {open && <p className="warn">This address isn’t encrypted. Anyone on the network can read what is sent.</p>}
    <div className="grid2"><label>Sign in with<select value={c.auth} onChange={(e) => up({ auth: e.target.value as Cluster['auth'] })}><option value="none">Nothing</option><option value="basic">User name and password</option><option value="apikey">API key</option><option value="bearer">Bearer token</option></select></label>
      {c.auth === 'basic' && <label>User name<input value={c.username} autoComplete="off" onChange={(e) => up({ username: e.target.value })} /></label>}</div>
    {c.auth === 'basic' && <label>Password<input type="password" autoComplete="off" placeholder={keep} value={s.password} onChange={(e) => upS({ password: e.target.value })} /></label>}
    {c.auth === 'apikey' && <label>API key (encoded)<input type="password" autoComplete="off" placeholder={keep} value={s.apiKey} onChange={(e) => upS({ apiKey: e.target.value })} /></label>}
    {c.auth === 'bearer' && <label>Token<input type="password" autoComplete="off" placeholder={keep} value={s.token} onChange={(e) => upS({ token: e.target.value })} /></label>}
    <label className="check"><input type="checkbox" checked={c.readOnly} onChange={(e) => up({ readOnly: e.target.checked })} />Read-only: block every change made from here</label>
    <details><summary>Certificates, proxy and timeout</summary>
      <label className="check"><input type="checkbox" checked={c.insecure} onChange={(e) => up({ insecure: e.target.checked })} />Accept any certificate (only for test clusters)</label>
      <label>CA certificate (PEM)<textarea value={c.caPem} onChange={(e) => up({ caPem: e.target.value })} /></label>
      <div className="grid2"><label>Client certificate (PEM)<textarea placeholder={keep} value={s.clientCert} onChange={(e) => upS({ clientCert: e.target.value })} /></label><label>Client key (PEM)<textarea placeholder={keep} value={s.clientKey} onChange={(e) => upS({ clientKey: e.target.value })} /></label></div>
      <div className="grid2"><label>Proxy<input value={c.proxy} placeholder="http://proxy:3128" onChange={(e) => up({ proxy: e.target.value })} /></label><label>Timeout (seconds)<input type="number" min={1} max={600} value={c.timeoutS} onChange={(e) => up({ timeoutS: Number(e.target.value) || 30 })} /></label></div></details>
    <details open={c.ai.access !== 'off'}><summary>What AI may do here</summary>
      <label>Access<select value={c.ai.access} onChange={(e) => up({ ai: { ...c.ai, access: e.target.value as 'off' } })}><option value="off">Nothing</option><option value="read">Read</option><option value="write" disabled={c.env === 'prod'}>Read, and ask me before each change</option></select></label>
      <label className="check"><input type="checkbox" checked={c.ai.shareValues} onChange={(e) => up({ ai: { ...c.ai, shareValues: e.target.checked } })} />Share document values. When off, AI sees field names, types and counts only.</label>
      <div className="grid2"><label>Only these indices (one per line, * allowed)<textarea value={allow} placeholder="All" onChange={(e) => setAllow(e.target.value)} /></label><label>Hide these fields<textarea value={mask} placeholder="email&#10;card.number" onChange={(e) => setMask(e.target.value)} /></label></div>
      <p className="quiet">These are guard rails. For a firm limit, give this cluster an API key that can only read.</p></details>
    {cluster && touched && <p className="warn">Saving replaces every secret of this cluster, so fill in all the ones it needs.</p>}
    <Err>{err}</Err>{ok && <p className="good" role="status">{ok}</p>}
    <div className="actions"><button type="button" disabled={busy} onClick={() => run(async () => { const r = await call<any>('clusters.test', { cluster: full(), secret: secret() }); setOk(`Connected to ${r.clusterName}: ${r.distribution} ${r.version}, ${r.ms} ms`) })}>Test</button><span /><button type="button" onClick={onClose}>Cancel</button><button className="main" disabled={busy}>Save</button></div>
  </form></Dialog>
}
