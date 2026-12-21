import { useState } from 'react'
import { api, type Point, type Summary, type TopRow } from '../api'
import { RankList, StackedBars } from '../components/charts'
import { DomainActions, ErrorNote, PageHead, Seg, useLoad } from '../components/ui'
import { fmtNum } from '../format'
import { Icons } from '../icons'

type Range = '24h' | '7d' | '30d'

export function Dashboard() {
  const [range, setRange] = useState<Range>('24h')
  const summary = useLoad(() => api<Summary>('/stats/summary'), [], 10_000)
  const series = useLoad(() => api<Point[]>(`/stats/timeseries?range=${range}`), [range], 10_000)
  const topDomains = useLoad(() => api<TopRow[]>(`/stats/top?kind=domains&range=${range}&limit=8`), [range], 10_000)
  const topBlocked = useLoad(() => api<TopRow[]>(`/stats/top?kind=blocked&range=${range}&limit=8`), [range], 10_000)
  const topClients = useLoad(() => api<TopRow[]>(`/stats/top?kind=clients&range=${range}&limit=8`), [range], 10_000)
  const s = summary.data

  return (
    <>
      <PageHead eyebrow={<><span className="dot" />Protegendo a rede</>} title="Sua rede," accent="em silêncio" lede="O que passou e o que foi barrado na sua rede.">
        <Seg label="Período" value={range} onChange={setRange} options={[['24h', '24 h'], ['7d', '7 dias'], ['30d', '30 dias']]} />
      </PageHead>
      <ErrorNote error={summary.error} />
      {s && s.log_dropped > 0 && (
        <div className="notice notice-warn" style={{ marginBottom: 16 }}>{Icons.warn}<span>{fmtNum(s.log_dropped)} consultas não entraram no histórico porque o disco estava lento. O bloqueio continuou normal.</span></div>
      )}
      <section className="grid grid-4" style={{ marginBottom: 16 }}>
        <Tile label="Consultas" swatch="var(--allowed)" value={s ? fmtNum(s.total_today) : '·'} sub="nas últimas 24 h" d={0.1} />
        <Tile label="Bloqueadas" swatch="var(--blocked)" value={s ? fmtNum(s.blocked_today) : '·'} unit={s ? `${s.blocked_pct.toLocaleString('pt-BR')}%` : undefined} sub={s ? `${fmtNum(s.auto_blocked_today)} pela detecção automática` : ''} d={0.16} />
        <Tile label="Tempo do DNS de saída" value={s ? s.upstream_avg_ms.toLocaleString('pt-BR') : '·'} unit="ms" sub={s ? `${s.cache_hit_pct.toLocaleString('pt-BR')}% respondido pelo cache` : ''} d={0.22} />
        <Tile label="Regras ativas" value={s ? fmtNum(s.rules_active) : '·'} sub="listas e regras suas" d={0.28} />
      </section>
      <section className="card appear" style={{ marginBottom: 16, '--d': '0.3s' } as React.CSSProperties}>
        <h2 className="section">Consultas no período</h2>
        {series.data && <StackedBars points={series.data} bucket={range === '24h' ? 'hour' : 'day'} />}
      </section>
      <section className="grid grid-3 appear" style={{ '--d': '0.36s' } as React.CSSProperties}>
        <div className="card">
          <h2 className="section">Mais bloqueados</h2>
          <RankList rows={topBlocked.data ?? []} color="var(--blocked)" empty="Nada bloqueado ainda." action={(r) => <DomainActions domain={r.key} blocked onDone={topBlocked.reload} />} />
        </div>
        <div className="card">
          <h2 className="section">Mais consultados</h2>
          <RankList rows={topDomains.data ?? []} color="var(--allowed)" empty="Sem consultas ainda." />
        </div>
        <div className="card">
          <h2 className="section">Aparelhos</h2>
          <RankList rows={topClients.data ?? []} color="#8a8a8a" empty="Nenhum aparelho ainda." />
        </div>
      </section>
    </>
  )
}

function Tile({ label, value, unit, sub, swatch, d }: { label: string; value: string; unit?: string; sub?: string; swatch?: string; d: number }) {
  return (
    <div className="card stat appear" style={{ '--d': `${d}s` } as React.CSSProperties}>
      <div className="label">{swatch && <span className="swatch" style={{ background: swatch }} />}{label}</div>
      <div className="value num">{value}{unit && <small>{unit}</small>}</div>
      {sub && <div className="sub">{sub}</div>}
    </div>
  )
}
