import { useEffect, useState, type FormEvent } from 'react'
import { api, type AiInfo, type AiVerdict, type SiteDomain, type SiteHit } from '../api'
import { DomainTable } from '../components/DomainTable'
import { Empty, ErrorNote, PageHead, Seg, toast, useLoad } from '../components/ui'
import { fmtDateTime, fmtNum } from '../format'
import { useClients } from '../hooks'
import { Icons } from '../icons'
import { t } from '../i18n'

type Range = '24h' | '7d' | '30d'

export function SitesPage() {
  const [tab, setTab] = useState<'history' | 'record'>('record')
  return (
    <>
      <PageHead title={t('O que um site', 'What a site', 'Lo que un sitio')} accent={t('carrega por trás', 'loads behind the scenes', 'carga por detrás')} lede={t('Escolha um site e veja todos os domínios que o aparelho usou ao abri-lo.', 'Pick a site and see every domain the device used when opening it.', 'Elige un sitio y mira todos los dominios que usó el dispositivo al abrirlo.')}>
        <Seg label={t('Modo', 'Mode', 'Modo')} value={tab} onChange={setTab} options={[['record', t('Por Gravação', 'By recording', 'Por grabación')], ['history', t('Pelo histórico', 'From history', 'Por historial')]]} />
      </PageHead>
      <div className="notice notice-warn" style={{ marginBottom: 18 }}>
        {Icons.warn}
        <span>{t('Bloquear domínios de vídeo, como googlevideo.com, quebra o site. Anúncios do YouTube vêm do mesmo lugar que os vídeos e não dá para bloquear por DNS.', 'Blocking video domains, like googlevideo.com, breaks the site. YouTube ads come from the same place as the videos and cannot be blocked by DNS.', 'Bloquear dominios de video, como googlevideo.com, rompe el sitio. Los anuncios de YouTube vienen del mismo lugar que los videos y no se pueden bloquear por DNS.')}</span>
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
        <input className="input" style={{ flex: '1 1 220px' }} placeholder={t('Nome do site, ex: youtube', 'Site name, e.g. youtube', 'Nombre del sitio, ej: youtube')} value={q} onChange={(e) => setQ(e.target.value)} aria-label={t('Site', 'Site', 'Sitio')} />
        <select className="select" value={client} onChange={(e) => setClient(e.target.value)} aria-label={t('Aparelho', 'Device', 'Dispositivo')}>
          <option value="">{t('Todos os aparelhos', 'All devices', 'Todos los dispositivos')}</option>
          {clients.map((c) => <option key={c.ip} value={c.ip}>{c.name ? `${c.name} (${c.ip})` : c.ip}</option>)}
        </select>
        <Seg label={t('Período', 'Period', 'Período')} value={range} onChange={setRange} options={[['24h', '24 h'], ['7d', t('7 dias', '7 days', '7 días')], ['30d', t('30 dias', '30 days', '30 días')]]} />
        <button className="btn btn-solid">{Icons.search}{t('Procurar', 'Search', 'Buscar')}</button>
      </form>
      <ErrorNote error={error} />
      {hits && hits.length === 0 && <div className="card"><Empty title={t('Nenhuma visita encontrada', 'No visit found', 'No se encontró ninguna visita')}>{t('Abra o site em um aparelho da rede e procure de novo.', 'Open the site on a device on the network and search again.', 'Abre el sitio en un dispositivo de la red y busca de nuevo.')}</Empty></div>}
      {hits && hits.length > 0 && (
        <>
          <div className="card">
            <h2 className="section">{t('Visitas', 'Visits', 'Visitas')} <span>{t(`${hits.length} encontradas`, `${hits.length} found`, `${hits.length} encontradas`)}</span></h2>
            <div className="row" style={{ gap: 8 }}>
              {hits.map((h) => {
                const active = open?.site === h.site && open?.client === h.client
                return (
                  <button key={`${h.site}-${h.client}`} className={`visit-card${active ? ' active' : ''}`} aria-pressed={active} onClick={() => setOpen(h)}>
                    {Icons.sites}
                    <span>
                      <span className="visit-site">{h.site}</span>
                      <span className="visit-meta">{h.client_name ?? h.client} · {t(`${fmtNum(h.visits)} consultas`, `${fmtNum(h.visits)} queries`, `${fmtNum(h.visits)} consultas`)} · {t('desde', 'since', 'desde')} {fmtDateTime(h.first_ts)}</span>
                    </span>
                  </button>
                )
              })}
            </div>
          </div>
          <div className="card">
            <h2 className="section">{open ? t(`Domínios usados por ${open.site}`, `Domains used by ${open.site}`, `Dominios usados por ${open.site}`) : t('Escolha uma visita', 'Pick a visit', 'Elige una visita')}{domains && <span>{t(`${domains.length} domínios`, `${domains.length} domains`, `${domains.length} dominios`)}</span>}</h2>
            {open ? domains && <DomainTable rows={domains} onChange={() => loadDomains(open)} /> : <p className="dim">{t('Clique numa visita acima para ver tudo o que ela carregou.', 'Click a visit above to see everything it loaded.', 'Haz clic en una visita arriba para ver todo lo que cargó.')}</p>}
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
    const timer = setInterval(() => setNow(Date.now()), 1000)
    return () => clearInterval(timer)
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
      toast(n ? (n === 1 ? t('A IA bloqueou 1 domínio', 'The AI blocked 1 domain', 'La IA bloqueó 1 dominio') : t(`A IA bloqueou ${n} domínios`, `The AI blocked ${n} domains`, `La IA bloqueó ${n} dominios`)) : t('A IA não achou anúncios nessa gravação', 'The AI found no ads in this recording', 'La IA no encontró anuncios en esta grabación'))
    } catch (e) {
      toast(t(`A IA não conseguiu analisar: ${(e as Error).message}`, `The AI could not review: ${(e as Error).message}`, `La IA no pudo analizar: ${(e as Error).message}`))
    } finally {
      setAnalyzing(false)
    }
  }
  const secs = rec ? Math.floor((now - rec.start) / 1000) : 0

  return (
    <div className="stack">
      <div className="card">
        <h2 className="section">{t('Como funciona', 'How it works', 'Cómo funciona')}</h2>
        <ol className="dim" style={{ paddingLeft: 18, display: 'flex', flexDirection: 'column', gap: 4, marginBottom: 18 }}>
          <li>{t('Escolha o aparelho e clique em Gravar.', 'Pick the device and click Record.', 'Elige el dispositivo y haz clic en Grabar.')}</li>
          <li>{t('Abra o site nesse aparelho e navegue um pouco.', 'Open the site on that device and browse a little.', 'Abre el sitio en ese dispositivo y navega un poco.')}</li>
          <li>{t('Volte aqui e clique em Parar. A gravação para sozinha em 10 minutos.', 'Come back here and click Stop. The recording stops by itself after 10 minutes.', 'Vuelve aquí y haz clic en Detener. La grabación se detiene sola a los 10 minutos.')}</li>
          <li>{aiOn ? t('Ao parar, a IA analisa os domínios e bloqueia os anúncios e rastreadores.', 'When you stop, the AI reviews the domains and blocks the ads and trackers.', 'Al detener, la IA analiza los dominios y bloquea los anuncios y rastreadores.') : t('Com a IA ligada em Configurações, ela analisa a gravação e bloqueia os anúncios sozinha.', 'With the AI turned on in Settings, it reviews the recording and blocks the ads by itself.', 'Con la IA activada en Configuración, analiza la grabación y bloquea los anuncios sola.')}</li>
        </ol>
        <div className="row">
          <select className="select" value={client} onChange={(e) => setClient(e.target.value)} disabled={!!rec} aria-label={t('Aparelho', 'Device', 'Dispositivo')}>
            <option value="">{t('Escolha o aparelho', 'Pick the device', 'Elige el dispositivo')}</option>
            {clients.map((c) => <option key={c.ip} value={c.ip}>{c.name ? `${c.name} (${c.ip})` : c.ip}</option>)}
          </select>
          {rec ? (
            <button className="btn btn-block" onClick={stop}>{Icons.stop}{t('Parar', 'Stop', 'Detener')} <span className="num">{String(Math.floor(secs / 60)).padStart(2, '0')}:{String(secs % 60).padStart(2, '0')}</span></button>
          ) : (
            <button className="btn btn-solid" onClick={start} disabled={!client}>{Icons.record}{t('Gravar', 'Record', 'Grabar')}</button>
          )}
        </div>
      </div>
      {rows && (
        <div className="card">
          <h2 className="section">{t('Domínios gravados', 'Recorded domains', 'Dominios grabados')} <span>{analyzing ? t('a IA está analisando…', 'the AI is reviewing…', 'la IA está analizando…') : rows.length}</span></h2>
          <DomainTable rows={rows} ai={verdicts} />
        </div>
      )}
    </div>
  )
}
