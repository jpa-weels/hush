import { useEffect, useRef, useState } from 'react'
import { api, pauseBlocking, resumeBlocking, type Pause, type Point, type Summary, type TopRow } from '../api'
import { RankList, StackedBars } from '../components/charts'
import { DomainActions, ErrorNote, PageHead, Seg, toast, useLoad } from '../components/ui'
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
  const pause = useLoad(() => api<Pause>('/pause'), [], 10_000)
  const paused = pause.data?.paused ?? false
  const s = summary.data

  return (
    <>
      <PageHead eyebrow={paused ? <><span className="dot dot-warn" />Bloqueio pausado</> : <><span className="dot" />Protegendo a rede</>} title="Sua rede," accent="em silêncio" lede="O que passou e o que foi barrado na sua rede.">
        <PauseControl paused={paused} onChange={pause.reload} />
        <Seg label="Período" value={range} onChange={setRange} options={[['24h', '24 h'], ['7d', '7 dias'], ['30d', '30 dias']]} />
      </PageHead>
      <ErrorNote error={summary.error} />
      {paused && (
        <div className="notice notice-warn" style={{ marginBottom: 16 }}>{Icons.pause}<span>
          {pause.data?.until ? `Bloqueio pausado até ${new Date(pause.data.until).toLocaleTimeString('pt-BR', { hour: '2-digit', minute: '2-digit' })}.` : 'Bloqueio pausado até você retomar.'} O DNS continua respondendo, mas nada é barrado.
        </span></div>
      )}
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

const PAUSE_OPTIONS: [number | null, string][] = [[5, '5 minutos'], [30, '30 minutos'], [60, '1 hora'], [null, 'Até eu retomar']]

/** Pauses blocking for a while. DNS keeps resolving. */
function PauseControl({ paused, onChange }: { paused: boolean; onChange: () => void }) {
  const [open, setOpen] = useState(false)
  const [busy, setBusy] = useState(false)
  const box = useRef<HTMLDivElement>(null)
  useEffect(() => {
    if (!open) return
    const close = (e: MouseEvent | KeyboardEvent) => {
      if (e instanceof KeyboardEvent ? e.key === 'Escape' : !box.current?.contains(e.target as Node)) setOpen(false)
    }
    document.addEventListener('mousedown', close)
    document.addEventListener('keydown', close)
    return () => { document.removeEventListener('mousedown', close); document.removeEventListener('keydown', close) }
  }, [open])

  const act = async (fn: () => Promise<void>, msg: string) => {
    setBusy(true)
    setOpen(false)
    try {
      await fn()
      toast(msg)
      onChange()
    } catch (e) {
      toast((e as Error).message)
    } finally {
      setBusy(false)
    }
  }

  if (paused) return <button className="btn btn-solid" disabled={busy} onClick={() => act(resumeBlocking, 'Bloqueio retomado')}>{Icons.play}Retomar bloqueio</button>
  return (
    <div className="pop" ref={box}>
      <button className="btn" disabled={busy} aria-haspopup="menu" aria-expanded={open} onClick={() => setOpen((o) => !o)}>{Icons.pause}Pausar bloqueio</button>
      {open && (
        <div className="pop-menu" role="menu">
          <div className="pop-title">Pausar por</div>
          {PAUSE_OPTIONS.map(([m, label]) => (
            <button key={label} role="menuitem" onClick={() => act(() => pauseBlocking(m), m === null ? 'Bloqueio pausado' : `Bloqueio pausado por ${label}`)}>{label}</button>
          ))}
        </div>
      )}
    </div>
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
