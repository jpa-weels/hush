import { useEffect, useState, type FormEvent } from 'react'
import { api, type AiInfo, type AiVerdict, type SiteDomain, type SiteHit } from '../api'
import { DomainTable } from '../components/DomainTable'
import { Empty, ErrorNote, PageHead, Seg, toast, useLoad } from '../components/ui'
import { fmtDateTime, fmtNum } from '../format'
import { useClients } from '../hooks'
import { Icons } from '../icons'

type Range = '24h' | '7d' | '30d'

export function SitesPage() {
  const [tab, setTab] = useState<'history' | 'record'>('history')
  return (
    <>
      <PageHead title="O que um site" accent="carrega por trás" lede="Escolha um site e veja todos os domínios que o aparelho usou ao abri-lo.">
        <Seg label="Modo" value={tab} onChange={setTab} options={[['history', 'Pelo histórico'], ['record', 'Gravar agora']]} />
      </PageHead>
      <div className="notice notice-warn" style={{ marginBottom: 18 }}>
        {Icons.warn}
        <span>Bloquear domínios de vídeo, como googlevideo.com, quebra o site. Anúncios do YouTube vêm do mesmo lugar que os vídeos e não dá para bloquear por DNS.</span>
      </div>
      {tab === 'history' ? <History /> : <Recorder />}
    </>
  )
}

function History() {
  const clients = useClients()
  const [q, setQ] = useState('')
  const [client, setClient] = useState('')
  const [range, setRange] = useState<Range>('24h')
  const [hits, setHits] = useState<SiteHit[] | null>(null)
  const [open, setOpen] = useState<SiteHit | null>(null)
  const [domains, setDomains] = useState<SiteDomain[] | null>(null)
  const [error, setError] = useState<string | null>(null)

  const search = async (e?: FormEvent) => {
    e?.preventDefault()
    if (!q.trim()) return
    setOpen(null)
    setDomains(null)
    try {
      const p = new URLSearchParams({ q: q.trim(), range })
      if (client) p.set('client', client)
      const found = await api<SiteHit[]>(`/sites/search?${p}`)
      setHits(found)
      if (found.length === 1) setOpen(found[0])
      setError(null)
    } catch (err) {
      setError((err as Error).message)
    }
  }

  const loadDomains = async (h: SiteHit) => {
    const p = new URLSearchParams({ site: h.site, client: h.client, range })
    setDomains(await api<SiteDomain[]>(`/sites/domains?${p}`))
  }
  useEffect(() => {
    if (open) loadDomains(open).catch((e) => setError(e.message))
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [open])

  return (
    <div className="stack">
      <form className="row" onSubmit={search}>
        <input className="input" style={{ flex: '1 1 220px' }} placeholder="Nome do site, ex: youtube" value={q} onChange={(e) => setQ(e.target.value)} aria-label="Site" />
        <select className="select" value={client} onChange={(e) => setClient(e.target.value)} aria-label="Aparelho">
          <option value="">Todos os aparelhos</option>
          {clients.map((c) => <option key={c.ip} value={c.ip}>{c.name ? `${c.name} (${c.ip})` : c.ip}</option>)}
        </select>
        <Seg label="Período" value={range} onChange={setRange} options={[['24h', '24 h'], ['7d', '7 dias'], ['30d', '30 dias']]} />
        <button className="btn btn-solid">{Icons.search}Procurar</button>
      </form>
      <ErrorNote error={error} />
      {hits && hits.length === 0 && <div className="card"><Empty title="Nenhuma visita encontrada">Abra o site em um aparelho da rede e procure de novo.</Empty></div>}
      {hits && hits.length > 0 && (
        <>
          <div className="card">
            <h2 className="section">Visitas <span>{hits.length} encontradas</span></h2>
            <div className="row" style={{ gap: 8 }}>
              {hits.map((h) => {
                const active = open?.site === h.site && open?.client === h.client
                return (
                  <button key={`${h.site}-${h.client}`} className="nav-link" aria-current={active ? 'page' : undefined}
                    style={{ height: 'auto', padding: '9px 12px', cursor: 'pointer', textAlign: 'left', borderColor: active ? undefined : 'var(--border)' }} onClick={() => setOpen(h)}>
                    {Icons.sites}
                    <span>
                      <span style={{ color: 'var(--text)', display: 'block' }}>{h.site}</span>
                      <span style={{ fontSize: 12 }}>{h.client_name ?? h.client} · {fmtNum(h.visits)} consultas · desde {fmtDateTime(h.first_ts)}</span>
                    </span>
                  </button>
                )
              })}
            </div>
          </div>
          <div className="card">
            <h2 className="section">{open ? <>Domínios usados por {open.site}</> : 'Escolha uma visita'}{domains && <span>{domains.length} domínios</span>}</h2>
            {open ? domains && <DomainTable rows={domains} onChange={() => loadDomains(open)} /> : <p className="dim">Clique numa visita acima para ver tudo o que ela carregou.</p>}
          </div>
        </>
      )}
    </div>
  )
}

function Recorder() {
  const clients = useClients()
  const [client, setClient] = useState('')
  const [rec, setRec] = useState<{ id: number; start: number } | null>(null)
  const [now, setNow] = useState(Date.now())
  const [rows, setRows] = useState<SiteDomain[] | null>(null)
  const ai = useLoad(() => api<AiInfo>('/ai'))
  const aiOn = !!ai.data && ai.data.enabled && ai.data.key_set
  const [verdicts, setVerdicts] = useState<Record<string, AiVerdict>>({})
  const [analyzing, setAnalyzing] = useState(false)

  useEffect(() => {
    if (!rec) return
    const t = setInterval(() => setNow(Date.now()), 1000)
    return () => clearInterval(t)
  }, [rec])

  const start = async () => {
    try {
      const r = await api<{ id: number }>('/record/start', { method: 'POST', body: { client } })
      setRows(null)
      setRec({ id: r.id, start: Date.now() })
    } catch (e) {
      toast((e as Error).message)
    }
  }
  const stop = async () => {
    if (!rec) return
    try {
      const got = await api<SiteDomain[]>(`/record/${rec.id}/stop`, { method: 'POST' })
      setRows(got)
      setVerdicts({})
      setRec(null)
      if (aiOn) await analyze(got)
    } catch (e) {
      toast((e as Error).message)
    }
    setRec(null)
  }

  /** Lists and rules already decided the rest; the AI looks at what is left. */
  const analyze = async (got: SiteDomain[]) => {
    const open = got.filter((r) => ['allowed', 'marked_auto', 'blocked_auto', 'allowed_ai', 'blocked_ai'].includes(r.status))
    if (open.length === 0) return
    setAnalyzing(true)
    try {
      const v = await api<AiVerdict[]>('/ai/review', { method: 'POST', body: { domains: open.map((r) => r.domain) } })
      const map = Object.fromEntries(v.map((x) => [x.domain, x]))
      setVerdicts(map)
      setRows(got.map((r) => (map[r.domain] && open.includes(r) ? { ...r, status: map[r.domain].block ? 'blocked_ai' : 'allowed_ai' } : r)))
      const n = v.filter((x) => x.block).length
      toast(n ? `A IA bloqueou ${n} ${n === 1 ? 'domínio' : 'domínios'}` : 'A IA não achou anúncios nessa gravação')
    } catch (e) {
      toast(`A IA não conseguiu analisar: ${(e as Error).message}`)
    } finally {
      setAnalyzing(false)
    }
  }
  const secs = rec ? Math.floor((now - rec.start) / 1000) : 0

  return (
    <div className="stack">
      <div className="card">
        <h2 className="section">Como funciona</h2>
        <ol className="dim" style={{ paddingLeft: 18, display: 'flex', flexDirection: 'column', gap: 4, marginBottom: 18 }}>
          <li>Escolha o aparelho e clique em Gravar.</li>
          <li>Abra o site nesse aparelho e navegue um pouco.</li>
          <li>Volte aqui e clique em Parar. A gravação para sozinha em 10 minutos.</li>
          <li>{aiOn ? 'Ao parar, a IA analisa os domínios e bloqueia os anúncios e rastreadores.' : 'Com a IA ligada em Configurações, ela analisa a gravação e bloqueia os anúncios sozinha.'}</li>
        </ol>
        <div className="row">
          <select className="select" value={client} onChange={(e) => setClient(e.target.value)} disabled={!!rec} aria-label="Aparelho">
            <option value="">Escolha o aparelho</option>
            {clients.map((c) => <option key={c.ip} value={c.ip}>{c.name ? `${c.name} (${c.ip})` : c.ip}</option>)}
          </select>
          {rec ? (
            <button className="btn btn-block" onClick={stop}>{Icons.stop}Parar <span className="num">{String(Math.floor(secs / 60)).padStart(2, '0')}:{String(secs % 60).padStart(2, '0')}</span></button>
          ) : (
            <button className="btn btn-solid" onClick={start} disabled={!client}>{Icons.record}Gravar</button>
          )}
        </div>
      </div>
      {rows && (
        <div className="card">
          <h2 className="section">Domínios gravados <span>{analyzing ? 'a IA está analisando…' : rows.length}</span></h2>
          <DomainTable rows={rows} ai={verdicts} />
        </div>
      )}
    </div>
  )
}
