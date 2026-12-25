import { useEffect, useMemo, useRef, useState } from 'react'
import type { Point, TopRow } from '../api'
import { fmtNum } from '../format'
import { locale, t } from '../i18n'

const H = 220
const PAD = { l: 44, r: 8, t: 10, b: 26 }

function niceMax(v: number) {
  if (v <= 4) return 4
  const p = 10 ** Math.floor(Math.log10(v))
  const m = [1, 2, 2.5, 5, 10].find((s) => s * p >= v) ?? 10
  return m * p
}

/** Stacked bars: allowed (bottom, blue) + blocked (top, orange). One axis, hover tooltip, table view. */
export function StackedBars({ points, bucket }: { points: Point[]; bucket: 'hour' | 'day' }) {
  const [hover, setHover] = useState<number | null>(null)
  const [table, setTable] = useState(false)
  const box = useRef<HTMLDivElement>(null)
  const [W, setW] = useState(720)
  useEffect(() => {
    const el = box.current
    if (!el) return
    const ro = new ResizeObserver(([e]) => setW(Math.max(280, Math.round(e.contentRect.width))))
    ro.observe(el)
    return () => ro.disconnect()
  }, [table])
  const max = useMemo(() => niceMax(Math.max(0, ...points.map((p) => p.total))), [points])
  const label = (ts: number) =>
    bucket === 'hour'
      ? new Date(ts).toLocaleTimeString(locale(), { hour: '2-digit', minute: '2-digit' })
      : new Date(ts).toLocaleDateString(locale(), { day: '2-digit', month: '2-digit' })

  if (points.length === 0) return <div className="empty"><strong>{t('Sem consultas ainda', 'No queries yet', 'Aún no hay consultas')}</strong>{t('Os números aparecem assim que os aparelhos usarem o DNS.', 'The numbers show up as soon as devices use the DNS.', 'Los números aparecen en cuanto los dispositivos usen el DNS.')}</div>

  const iw = W - PAD.l - PAD.r
  const ih = H - PAD.t - PAD.b
  const slot = iw / points.length
  const bw = Math.max(2, Math.min(28, slot * 0.62))
  const y = (v: number) => PAD.t + ih - (v / max) * ih
  const ticks = [0, max / 2, max]
  const every = Math.ceil(points.length / Math.max(3, Math.floor(W / 90)))
  const hp = hover !== null ? points[hover] : null

  return (
    <div>
      <div className="row" style={{ marginBottom: 12, fontSize: 12.5, color: 'var(--muted)' }}>
        <span className="row" style={{ gap: 6 }}><span className="swatch" style={{ background: 'var(--allowed)' }} />{t('Liberadas', 'Allowed', 'Permitidas')}</span>
        <span className="row" style={{ gap: 6 }}><span className="swatch" style={{ background: 'var(--blocked)' }} />{t('Bloqueadas', 'Blocked', 'Bloqueadas')}</span>
        <span className="spacer" />
        <button className="btn btn-ghost btn-sm" onClick={() => setTable(!table)}>{table ? t('Ver gráfico', 'Show chart', 'Ver gráfico') : t('Ver tabela', 'Show table', 'Ver tabla')}</button>
      </div>
      {table ? (
        <div className="table-wrap" style={{ maxHeight: 260, overflowY: 'auto' }}>
          <table>
            <thead><tr><th>{bucket === 'hour' ? t('Hora', 'Hour', 'Hora') : t('Dia', 'Day', 'Día')}</th><th>{t('Consultas', 'Queries', 'Consultas')}</th><th>{t('Bloqueadas', 'Blocked', 'Bloqueadas')}</th></tr></thead>
            <tbody>{points.map((p) => <tr key={p.ts}><td>{label(p.ts)}</td><td className="num">{fmtNum(p.total)}</td><td className="num">{fmtNum(p.blocked)}</td></tr>)}</tbody>
          </table>
        </div>
      ) : (
        <div style={{ position: 'relative' }} ref={box}>
          <svg viewBox={`0 0 ${W} ${H}`} width={W} height={H} style={{ display: 'block' }} role="img" aria-label={t('Consultas liberadas e bloqueadas ao longo do tempo', 'Allowed and blocked queries over time', 'Consultas permitidas y bloqueadas a lo largo del tiempo')} onMouseLeave={() => setHover(null)}>
            {ticks.map((t) => (
              <g key={t}>
                <line x1={PAD.l} x2={W - PAD.r} y1={y(t)} y2={y(t)} stroke="rgba(255,255,255,0.07)" />
                <text x={PAD.l - 8} y={y(t) + 4} textAnchor="end" fontSize="11" fill="#7a7a7a" className="num">{fmtNum(t)}</text>
              </g>
            ))}
            {points.map((p, i) => {
              const cx = PAD.l + slot * i + slot / 2
              const x = cx - bw / 2
              const allowed = p.total - p.blocked
              const yA = y(allowed)
              const yT = y(p.total)
              const gap = p.blocked > 0 && allowed > 0 ? 2 : 0
              const dim = hover !== null && hover !== i ? 0.45 : 1
              return (
                <g key={p.ts} opacity={dim}>
                  {allowed > 0 && <rect x={x} y={yA} width={bw} height={Math.max(1, PAD.t + ih - yA)} rx={p.blocked > 0 ? 0 : 3} fill="var(--allowed)" />}
                  {p.blocked > 0 && <rect x={x} y={yT} width={bw} height={Math.max(1, yA - yT - gap)} rx={3} fill="var(--blocked)" />}
                  {i % every === 0 && <text x={cx} y={H - 8} textAnchor="middle" fontSize="11" fill="#7a7a7a">{label(p.ts)}</text>}
                  <rect x={PAD.l + slot * i} y={PAD.t} width={slot} height={ih} fill="transparent" onMouseEnter={() => setHover(i)} />
                </g>
              )
            })}
          </svg>
          {hp && hover !== null && (
            <div
              role="tooltip"
              style={{
                position: 'absolute', top: 0, left: `${((PAD.l + slot * hover + slot / 2) / W) * 100}%`, transform: 'translate(-50%, -100%)',
                background: '#161616', border: '1px solid var(--border-strong)', borderRadius: 8, padding: '8px 10px', fontSize: 12.5, pointerEvents: 'none', whiteSpace: 'nowrap',
              }}
            >
              <div style={{ color: 'var(--muted)', marginBottom: 4 }}>{label(hp.ts)}</div>
              <div className="row" style={{ gap: 6 }}><span className="swatch" style={{ background: 'var(--allowed)' }} />{t('Liberadas', 'Allowed', 'Permitidas')} <b className="num">{fmtNum(hp.total - hp.blocked)}</b></div>
              <div className="row" style={{ gap: 6 }}><span className="swatch" style={{ background: 'var(--blocked)' }} />{t('Bloqueadas', 'Blocked', 'Bloqueadas')} <b className="num">{fmtNum(hp.blocked)}</b></div>
            </div>
          )}
        </div>
      )}
    </div>
  )
}

/** Ranked list with thin bars, single series (no legend). */
export function RankList({ rows, color, empty, action }: { rows: TopRow[]; color: string; empty: string; action?: (r: TopRow) => React.ReactNode }) {
  if (rows.length === 0) return <div className="empty" style={{ padding: 24 }}>{empty}</div>
  const max = Math.max(...rows.map((r) => r.count))
  return (
    <ol style={{ listStyle: 'none', display: 'flex', flexDirection: 'column', gap: 10 }}>
      {rows.map((r) => (
        <li key={r.key} title={`${r.name ?? r.key}: ${fmtNum(r.count)}`}>
          <div className="row" style={{ gap: 8, fontSize: 13, flexWrap: 'nowrap' }}>
            <span style={{ overflow: 'hidden', textOverflow: 'ellipsis', whiteSpace: 'nowrap', flex: 1 }}>
              {r.name ? <>{r.name} <span className="dim">{r.key}</span></> : r.key}
            </span>
            <span className="num dim">{fmtNum(r.count)}</span>
            {action?.(r)}
          </div>
          <div style={{ marginTop: 5, height: 4, borderRadius: 4, background: 'rgba(255,255,255,0.05)' }}>
            <div style={{ width: `${(r.count / max) * 100}%`, height: '100%', borderRadius: 4, background: color }} />
          </div>
        </li>
      ))}
    </ol>
  )
}
