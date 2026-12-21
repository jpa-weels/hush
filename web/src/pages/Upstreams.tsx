import { useEffect, useState } from 'react'
import { api, type Upstream, type UpstreamKind } from '../api'
import { ErrorNote, PageHead, toast, useLoad } from '../components/ui'
import { Icons } from '../icons'

const KIND: Record<UpstreamKind, string> = { udp: 'Comum', doh: 'HTTPS (DoH)', dot: 'TLS (DoT)' }
const PLACEHOLDER: Record<UpstreamKind, string> = { udp: '1.1.1.1:53', doh: 'https://cloudflare-dns.com/dns-query@1.1.1.1', dot: 'one.one.one.one@1.1.1.1' }
type Probe = { ok: boolean; ms?: number; error?: string }

export function UpstreamsPage() {
  const saved = useLoad(() => api<Upstream[]>('/upstreams'))
  const presets = useLoad(() => api<Upstream[]>('/upstreams/presets'))
  const [list, setList] = useState<Upstream[]>([])
  const [probes, setProbes] = useState<Record<number, Probe | 'busy'>>({})
  const [error, setError] = useState<string | null>(null)
  const [dirty, setDirty] = useState(false)

  useEffect(() => { if (saved.data) setList(saved.data) }, [saved.data])

  const edit = (next: Upstream[]) => { setList(next); setDirty(true); setProbes({}) }
  const move = (i: number, d: number) => {
    const n = [...list]
    ;[n[i], n[i + d]] = [n[i + d], n[i]]
    edit(n)
  }
  const save = async () => {
    try {
      await api('/upstreams', { method: 'PUT', body: list })
      setDirty(false)
      setError(null)
      toast('DNS de saída salvo')
    } catch (e) {
      setError((e as Error).message)
    }
  }
  const test = async (i: number) => {
    setProbes((p) => ({ ...p, [i]: 'busy' }))
    const r = await api<Probe>('/upstreams/test', { method: 'POST', body: list[i] }).catch((e) => ({ ok: false, error: (e as Error).message }))
    setProbes((p) => ({ ...p, [i]: r }))
  }

  return (
    <>
      <PageHead title="Para onde vão" accent="as consultas" lede="O que não é bloqueado é perguntado a estes servidores, nesta ordem. Se o primeiro falhar, o próximo responde.">
        <button className="btn btn-solid" disabled={!dirty} onClick={save}>{Icons.check}Salvar</button>
      </PageHead>
      <ErrorNote error={error ?? saved.error} />
      <div className="stack appear" style={{ marginTop: error ? 14 : 0 }}>
        {list.map((u, i) => {
          const p = probes[i]
          return (
            <div key={i} className="card row" style={{ alignItems: 'flex-end' }}>
              <div className="num dim" style={{ width: 22, paddingBottom: 8 }}>{i + 1}</div>
              <div className="field" style={{ flex: '1 1 160px' }}>
                <label>Nome</label>
                <input className="input" value={u.name} onChange={(e) => edit(list.map((x, j) => (j === i ? { ...x, name: e.target.value } : x)))} />
              </div>
              <div className="field">
                <label>Tipo</label>
                <select className="select" value={u.kind} onChange={(e) => edit(list.map((x, j) => (j === i ? { ...x, kind: e.target.value as UpstreamKind } : x)))}>
                  {Object.entries(KIND).map(([k, l]) => <option key={k} value={k}>{l}</option>)}
                </select>
              </div>
              <div className="field" style={{ flex: '3 1 280px' }}>
                <label>Endereço</label>
                <input className="input" value={u.addr} placeholder={PLACEHOLDER[u.kind]} onChange={(e) => edit(list.map((x, j) => (j === i ? { ...x, addr: e.target.value } : x)))} />
              </div>
              <div className="row" style={{ gap: 4 }}>
                <button className="btn btn-sm" onClick={() => test(i)} disabled={p === 'busy'}>{Icons.bolt}Testar</button>
                <button className="btn btn-sm btn-ghost" aria-label="Subir" disabled={i === 0} onClick={() => move(i, -1)}>{Icons.up}</button>
                <button className="btn btn-sm btn-ghost" aria-label="Descer" disabled={i === list.length - 1} onClick={() => move(i, 1)}>{Icons.down}</button>
                <button className="btn btn-sm btn-ghost" aria-label="Remover" disabled={list.length === 1} onClick={() => edit(list.filter((_, j) => j !== i))}>{Icons.trash}</button>
              </div>
              {p && p !== 'busy' && (
                <div style={{ flexBasis: '100%', paddingLeft: 32, fontSize: 13 }} className={p.ok ? '' : 'error-text'}>
                  {p.ok ? <span className="tag tag-allowed">{Icons.check}Respondeu em {p.ms} ms</span> : `Não respondeu: ${p.error}`}
                </div>
              )}
            </div>
          )
        })}
        <div className="card">
          <h2 className="section">Adicionar <span>um clique</span></h2>
          <div className="row" style={{ gap: 8 }}>
            {presets.data?.map((p) => (
              <button key={p.name} className="btn btn-sm" onClick={() => edit([...list, p])}>{Icons.plus}{p.name}</button>
            ))}
            <button className="btn btn-sm btn-ghost" onClick={() => edit([...list, { name: 'Novo', kind: 'udp', addr: '' }])}>{Icons.plus}Outro</button>
          </div>
          <p className="dim" style={{ fontSize: 12.5, marginTop: 12 }}>HTTPS e TLS escondem suas consultas do provedor de internet. Informe o IP junto, depois do @.</p>
        </div>
      </div>
    </>
  )
}
