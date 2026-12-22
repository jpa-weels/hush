import { useState } from 'react'
import { api, type Client, type UsageRow } from '../api'
import { Empty, ErrorNote, Seg, useLoad } from '../components/ui'
import { fmtDateTime, fmtNum } from '../format'
import { clientLabel } from '../hooks'

/** Aparelhos > Uso: per service a device used, today or in the last 7 days. */
export function UsageCard({ clients }: { clients: Client[] }) {
  const [client, setClient] = useState('')
  const [days, setDays] = useState<'1' | '7'>('1')
  const ip = client || clients[0]?.ip || ''
  const usage = useLoad(
    () => (ip ? api<{ from_ms: number; services: UsageRow[] }>(`/usage?client=${encodeURIComponent(ip)}&days=${days}`) : Promise.resolve({ from_ms: 0, services: [] })),
    [ip, days],
    60000,
  )
  const rows = usage.data?.services ?? []

  return (
    <section className="card stack appear" style={{ marginTop: 16 }}>
      <div className="row" style={{ justifyContent: 'space-between', alignItems: 'flex-start' }}>
        <div>
          <h2 className="section" style={{ margin: 0 }}>Uso por aparelho</h2>
          <p className="dim" style={{ margin: '4px 0 0', fontSize: 13 }}>
            Os serviços das Categorias que o aparelho usou. Minutos ativos é uma estimativa pelo DNS: conta os minutos em que o aparelho falou com o serviço. Bloqueadas são as tentativas barradas.
          </p>
        </div>
        <div className="row" style={{ gap: 8 }}>
          <select className="select" value={ip} onChange={(e) => setClient(e.target.value)} aria-label="Aparelho">
            {clients.map((c) => <option key={c.ip} value={c.ip}>{clientLabel(c.ip, clients)}{c.name ? ` (${c.ip})` : ''}</option>)}
          </select>
          <Seg label="Período" value={days} onChange={setDays} options={[['1', 'Hoje'], ['7', '7 dias']]} />
        </div>
      </div>
      <ErrorNote error={usage.error} />
      {rows.length === 0 ? (
        <Empty title="Nada por aqui">{ip ? 'Esse aparelho não usou nenhum serviço das Categorias no período.' : 'Nenhum aparelho usou o DNS ainda.'}</Empty>
      ) : (
        <div className="table-wrap">
          <table>
            <thead><tr><th>Serviço</th><th className="num">Minutos ativos</th><th className="num">Consultas</th><th className="num">Bloqueadas</th><th>Última vez</th></tr></thead>
            <tbody>
              {rows.map((r) => (
                <tr key={r.service}>
                  <td>{r.name}<div className="dim" style={{ fontSize: 11.5 }}>{r.card_name}</div></td>
                  <td className="num">{fmtMinutes(r.minutes)}</td>
                  <td className="num">{fmtNum(r.queries)}</td>
                  <td className="num">{r.blocked > 0 ? <span className="usage-blocked">{fmtNum(r.blocked)}</span> : <span className="dim">0</span>}</td>
                  <td className="dim">{fmtDateTime(r.last_ts)}</td>
                </tr>
              ))}
            </tbody>
          </table>
        </div>
      )}
    </section>
  )
}

function fmtMinutes(m: number): string {
  if (m < 60) return `${m} min`
  const h = Math.floor(m / 60)
  return m % 60 ? `${h} h ${m % 60} min` : `${h} h`
}
