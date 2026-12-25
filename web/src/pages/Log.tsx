import { useEffect, useRef, useState } from 'react'
import { api, type LiveEvent, type LogRow, type Reason } from '../api'
import { ActionTag, DomainActions, Empty, ErrorNote, PageHead, Pager, Switch, reasonText, usePager } from '../components/ui'
import { fmtTime, qtypeName } from '../format'
import { clientLabel, useClients, useListNames } from '../hooks'
import { Icons } from '../icons'
import { t } from '../i18n'

/** Rows kept while live; older ones come back with the arrows. */
const MAX_LIVE = 1000

export function LogPage() {
  const [rows, setRows] = useState<LogRow[]>([])
  const [error, setError] = useState<string | null>(null)
  const [client, setClient] = useState('')
  const [q, setQ] = useState('')
  const [onlyBlocked, setOnlyBlocked] = useState(false)
  // Starts on every time the page opens; turning it off lasts only until you leave.
  const [live, setLive] = useState(true)
  const [more, setMore] = useState(true)
  const pager = usePager(rows, 'log')
  // Paging back looks at history: live stops so the rows do not slide under you.
  useEffect(() => {
    if (pager.page > 1) setLive(false)
  }, [pager.page])
  // Rules added from this page: domain -> what the user chose. A rule also covers subdomains.
  const [over, setOver] = useState<Record<string, 'block' | 'allow'>>({})
  const view = (r: LogRow): { action: 'allow' | 'block'; reason: Reason } => {
    const hit = Object.keys(over).filter((d) => r.domain === d || r.domain.endsWith(`.${d}`)).sort((a, b) => b.length - a.length)[0]
    if (!hit) return { action: r.action, reason: r.reason }
    return over[hit] === 'block' ? { action: 'block', reason: { kind: 'manual_block' } } : { action: 'allow', reason: { kind: 'manual_allow' } }
  }
  const listNames = useListNames()
  const clients = useClients()
  const filters = useRef({ client, q, onlyBlocked })
  filters.current = { client, q, onlyBlocked }

  const query = (before?: number) => {
    const p = new URLSearchParams({ limit: String(pager.size) })
    if (client) p.set('client', client)
    if (q.trim()) p.set('q', q.trim())
    if (onlyBlocked) p.set('only_blocked', 'true')
    if (before) p.set('before_ts', String(before))
    return api<LogRow[]>(`/log?${p}`)
  }

  const load = () => query().then((r) => { setRows(r); setMore(r.length === pager.size); pager.setPage(1); setError(null) }).catch((e) => setError(e.message))
  useEffect(() => {
    const t = setTimeout(load, 250)
    return () => clearTimeout(t)
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [client, q, onlyBlocked, pager.size])

  useEffect(() => {
    if (!live) return
    const es = new EventSource(`/api/log/live${client ? `?client=${encodeURIComponent(client)}` : ''}`)
    es.onmessage = (m) => {
      const ev = JSON.parse(m.data) as LiveEvent
      const f = filters.current
      if (f.onlyBlocked && ev.action !== 'block') return
      if (f.q && !ev.domain.includes(f.q.trim().toLowerCase())) return
      setRows((r) => [{ ...ev, client: String(ev.client), client_name: null }, ...r].slice(0, MAX_LIVE))
    }
    es.onerror = () => setError(t('A conexão ao vivo caiu. Tentando de novo.', 'The live connection dropped. Trying again.', 'La conexión en vivo se cayó. Intentando de nuevo.'))
    es.onopen = () => setError(null)
    return () => es.close()
  }, [live, client])

  const older = async () => {
    const last = rows[rows.length - 1]
    if (!last) return
    const r = await query(last.ts_ms)
    setRows((x) => [...x, ...r])
    setMore(r.length === pager.size)
    if (r.length > 0) pager.setPage(pager.page + 1)
  }

  return (
    <>
      <PageHead title={t('Cada consulta,', 'Every query,', 'Cada consulta,')} accent={t('em tempo real', 'in real time', 'en tiempo real')} lede={t('Veja o que cada aparelho pediu e bloqueie com um clique.', 'See what each device asked for and block it with one click.', 'Mira lo que pidió cada dispositivo y bloquéalo con un clic.')}>
        <label className="row" style={{ gap: 8, fontSize: 13, color: 'var(--muted)' }}>
          <Switch checked={live} onChange={(v) => { setLive(v); if (v) pager.setPage(1) }} label={t('Ao vivo', 'Live', 'En vivo')} />{t('Ao vivo', 'Live', 'En vivo')}
        </label>
      </PageHead>
      <div className="row" style={{ marginBottom: 14 }}>
        <div className="row" style={{ position: 'relative', flex: '1 1 240px', gap: 0 }}>
          <span style={{ position: 'absolute', left: 10, width: 16, color: 'var(--faint)', display: 'flex' }}>{Icons.search}</span>
          <input className="input" style={{ paddingLeft: 34, width: '100%' }} placeholder={t('Buscar domínio', 'Search domain', 'Buscar dominio')} value={q} onChange={(e) => setQ(e.target.value)} aria-label={t('Buscar domínio', 'Search domain', 'Buscar dominio')} />
        </div>
        <select className="select" value={client} onChange={(e) => setClient(e.target.value)} aria-label={t('Aparelho', 'Device', 'Dispositivo')}>
          <option value="">{t('Todos os aparelhos', 'All devices', 'Todos los dispositivos')}</option>
          {clients.map((c) => <option key={c.ip} value={c.ip}>{c.name ? `${c.name} (${c.ip})` : c.ip}</option>)}
        </select>
        <label className="row" style={{ gap: 8, fontSize: 13, color: 'var(--muted)' }}>
          <Switch checked={onlyBlocked} onChange={setOnlyBlocked} label={t('Só bloqueados', 'Blocked only', 'Solo bloqueados')} />{t('Só bloqueados', 'Blocked only', 'Solo bloqueados')}
        </label>
      </div>
      <ErrorNote error={error} />
      <div className="table-wrap appear" style={{ marginTop: error ? 14 : 0 }}>
        {rows.length === 0 ? (
          <Empty title={t('Nenhuma consulta encontrada', 'No query found', 'No se encontró ninguna consulta')}>{t('Mude os filtros ou espere os aparelhos usarem a internet.', 'Change the filters or wait for devices to use the internet.', 'Cambia los filtros o espera a que los dispositivos usen internet.')}</Empty>
        ) : (
          <table>
            <thead><tr><th>{t('Hora', 'Time', 'Hora')}</th><th>{t('Aparelho', 'Device', 'Dispositivo')}</th><th>{t('Domínio', 'Domain', 'Dominio')}</th><th>{t('Tipo', 'Type', 'Tipo')}</th><th>{t('Situação', 'Status', 'Estado')}</th><th>{t('Motivo', 'Reason', 'Motivo')}</th><th>{t('Tempo', 'Duration', 'Duración')}</th><th /></tr></thead>
            <tbody>
              {pager.slice.map((r, i) => {
                const v = view(r)
                return (
                <tr key={`${r.ts_ms}-${i}`}>
                  <td className="dim num">{fmtTime(r.ts_ms)}</td>
                  <td className="dim">{r.client_name ?? clientLabel(r.client, clients)}</td>
                  <td className="domain">{r.domain}</td>
                  <td className="dim">{qtypeName(r.qtype)}</td>
                  <td><ActionTag action={v.action} reason={v.reason} /></td>
                  <td className="dim">{reasonText(v.reason, listNames) || (r.cached ? 'Cache' : r.upstream ?? '—')}</td>
                  <td className="dim num">{r.elapsed_us < 1000 ? `${r.elapsed_us} µs` : `${Math.round(r.elapsed_us / 1000)} ms`}</td>
                  <td className="actions"><DomainActions domain={r.domain} blocked={v.action === 'block'} onDone={(kind) => setOver((o) => ({ ...o, [r.domain]: kind }))} /></td>
                </tr>
                )
              })}
            </tbody>
          </table>
        )}
      </div>
      <Pager pager={pager} more={more} onNext={older} />
    </>
  )
}
