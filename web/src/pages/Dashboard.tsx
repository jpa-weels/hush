import { useEffect, useRef, useState } from 'react'
import { api, pauseBlocking, resumeBlocking, type Pause, type Point, type Summary, type TopRow } from '../api'
import { RankList, StackedBars } from '../components/charts'
import { DomainActions, ErrorNote, PageHead, Seg, toast, useLoad } from '../components/ui'
import { fmtNum } from '../format'
import { locale, t } from '../i18n'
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
      <PageHead eyebrow={paused ? <><span className="dot dot-warn" />{t('Bloqueio pausado', 'Blocking paused', 'Bloqueo en pausa')}</> : <><span className="dot" />{t('Protegendo a rede', 'Protecting the network', 'Protegiendo la red')}</>}
        title={t('Sua rede,', 'Your network,', 'Tu red,')} accent={t('em silêncio', 'in silence', 'en silencio')} lede={t('O que passou e o que foi barrado na sua rede.', 'What went through and what was stopped on your network.', 'Lo que pasó y lo que se bloqueó en tu red.')}>
        <PauseControl paused={paused} onChange={pause.reload} />
        <Seg label={t('Período', 'Period', 'Período')} value={range} onChange={setRange} options={[['24h', '24 h'], ['7d', t('7 dias', '7 days', '7 días')], ['30d', t('30 dias', '30 days', '30 días')]]} />
      </PageHead>
      <ErrorNote error={summary.error} />
      {paused && (
        <div className="notice notice-warn" style={{ marginBottom: 16 }}>{Icons.pause}<span>
          {pause.data?.until
            ? (() => { const h = new Date(pause.data.until).toLocaleTimeString(locale(), { hour: '2-digit', minute: '2-digit' }); return t(`Bloqueio pausado até ${h}.`, `Blocking paused until ${h}.`, `Bloqueo en pausa hasta las ${h}.`) })()
            : t('Bloqueio pausado até você retomar.', 'Blocking paused until you resume it.', 'Bloqueo en pausa hasta que lo reanudes.')}{' '}
          {t('O DNS continua respondendo, mas nada é barrado.', 'DNS keeps answering, but nothing is blocked.', 'El DNS sigue respondiendo, pero no se bloquea nada.')}
        </span></div>
      )}
      {s && s.log_dropped > 0 && (
        <div className="notice notice-warn" style={{ marginBottom: 16 }}>{Icons.warn}<span>{t(`${fmtNum(s.log_dropped)} consultas não entraram no histórico porque o disco estava lento. O bloqueio continuou normal.`, `${fmtNum(s.log_dropped)} queries did not make it into the history because the disk was slow. Blocking went on as usual.`, `${fmtNum(s.log_dropped)} consultas no entraron en el historial porque el disco estaba lento. El bloqueo siguió normal.`)}</span></div>
      )}
      <section className="grid grid-4" style={{ marginBottom: 16 }}>
        <Tile label={t('Consultas', 'Queries', 'Consultas')} swatch="var(--allowed)" value={s ? fmtNum(s.total_today) : '·'} sub={t('nas últimas 24 h', 'in the last 24 h', 'en las últimas 24 h')} d={0.1} />
        <Tile label={t('Bloqueadas', 'Blocked', 'Bloqueadas')} swatch="var(--blocked)" value={s ? fmtNum(s.blocked_today) : '·'} unit={s ? `${s.blocked_pct.toLocaleString(locale())}%` : undefined} sub={s ? t(`${fmtNum(s.auto_blocked_today)} pela detecção automática`, `${fmtNum(s.auto_blocked_today)} by automatic detection`, `${fmtNum(s.auto_blocked_today)} por la detección automática`) : ''} d={0.16} />
        <Tile label={t('Tempo do DNS de saída', 'Upstream DNS time', 'Tiempo del DNS de salida')} value={s ? s.upstream_avg_ms.toLocaleString(locale()) : '·'} unit="ms" sub={s ? t(`${s.cache_hit_pct.toLocaleString(locale())}% respondido pelo cache`, `${s.cache_hit_pct.toLocaleString(locale())}% answered from the cache`, `${s.cache_hit_pct.toLocaleString(locale())}% respondido por la caché`) : ''} d={0.22} />
        <Tile label={t('Regras ativas', 'Active rules', 'Reglas activas')} value={s ? fmtNum(s.rules_active) : '·'} sub={t('listas e regras suas', 'lists and your rules', 'listas y tus reglas')} d={0.28} />
      </section>
      <section className="card appear" style={{ marginBottom: 16, '--d': '0.3s' } as React.CSSProperties}>
        <h2 className="section">{t('Consultas no período', 'Queries in the period', 'Consultas en el período')}</h2>
        {series.data && <StackedBars points={series.data} bucket={range === '24h' ? 'hour' : 'day'} />}
      </section>
      <section className="grid grid-3 appear" style={{ '--d': '0.36s' } as React.CSSProperties}>
        <div className="card">
          <h2 className="section">{t('Mais bloqueados', 'Most blocked', 'Más bloqueados')}</h2>
          <RankList rows={topBlocked.data ?? []} color="var(--blocked)" empty={t('Nada bloqueado ainda.', 'Nothing blocked yet.', 'Nada bloqueado aún.')} action={(r) => <DomainActions domain={r.key} blocked onDone={topBlocked.reload} />} />
        </div>
        <div className="card">
          <h2 className="section">{t('Mais consultados', 'Most queried', 'Más consultados')}</h2>
          <RankList rows={topDomains.data ?? []} color="var(--allowed)" empty={t('Sem consultas ainda.', 'No queries yet.', 'Aún no hay consultas.')} />
        </div>
        <div className="card">
          <h2 className="section">{t('Aparelhos', 'Devices', 'Dispositivos')}</h2>
          <RankList rows={topClients.data ?? []} color="#8a8a8a" empty={t('Nenhum aparelho ainda.', 'No devices yet.', 'Aún no hay dispositivos.')} />
        </div>
      </section>
    </>
  )
}

const pauseOptions = (): [number | null, string][] => [
  [5, t('5 minutos', '5 minutes', '5 minutos')],
  [30, t('30 minutos', '30 minutes', '30 minutos')],
  [60, t('1 hora', '1 hour', '1 hora')],
  [null, t('Até eu retomar', 'Until I resume', 'Hasta que lo reanude')],
]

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

  if (paused) return <button className="btn btn-solid" disabled={busy} onClick={() => act(resumeBlocking, t('Bloqueio retomado', 'Blocking resumed', 'Bloqueo reanudado'))}>{Icons.play}{t('Retomar bloqueio', 'Resume blocking', 'Reanudar bloqueo')}</button>
  return (
    <div className="pop" ref={box}>
      <button className="btn" disabled={busy} aria-haspopup="menu" aria-expanded={open} onClick={() => setOpen((o) => !o)}>{Icons.pause}{t('Pausar bloqueio', 'Pause blocking', 'Pausar bloqueo')}</button>
      {open && (
        <div className="pop-menu" role="menu">
          <div className="pop-title">{t('Pausar por', 'Pause for', 'Pausar por')}</div>
          {pauseOptions().map(([m, label]) => (
            <button key={label} role="menuitem" onClick={() => act(() => pauseBlocking(m), m === null ? t('Bloqueio pausado', 'Blocking paused', 'Bloqueo en pausa') : t(`Bloqueio pausado por ${label}`, `Blocking paused for ${label}`, `Bloqueo en pausa por ${label}`))}>{label}</button>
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
