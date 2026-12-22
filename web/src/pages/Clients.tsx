import { useState } from 'react'
import { api, type Client } from '../api'
import { Empty, ErrorNote, PageHead, toast, useLoad } from '../components/ui'
import { navigate } from '../router'
import { UsageCard } from './Usage'

export function ClientsPage() {
  const { data, error, reload } = useLoad(() => api<Client[]>('/clients'))
  // devices away from the network keep their name under the MAC; they show up again when they come back
  const present = (data ?? []).filter((c) => !c.ip.startsWith('mac:'))
  const [names, setNames] = useState<Record<string, string>>({})

  const [busy, setBusy] = useState(false)

  const remove = async (c: Client) => {
    const who = c.name ? `${c.name} (${c.ip})` : c.ip
    if (!confirm(`Apagar ${who} da lista? Se ele voltar a usar este DNS, aparece de novo.`)) return
    try {
      await api(`/clients/${encodeURIComponent(c.ip)}`, { method: 'DELETE' })
      toast('Aparelho apagado')
      reload()
    } catch (e) {
      toast((e as Error).message)
    }
  }

  const prune = async () => {
    if (!confirm('Deixar só os aparelhos que usaram este DNS nas últimas 24 horas? Os outros saem da lista, com os nomes. Se voltarem a usar, aparecem de novo.')) return
    setBusy(true)
    try {
      const r = await api<{ removed: number }>('/clients/prune', { method: 'POST' })
      toast(r.removed === 0 ? 'Todos estão ativos' : r.removed === 1 ? '1 aparelho saiu da lista' : `${r.removed} aparelhos saíram da lista`)
      reload()
    } catch (e) {
      toast((e as Error).message)
    } finally {
      setBusy(false)
    }
  }

  const save = async (ip: string) => {
    try {
      await api(`/clients/${encodeURIComponent(ip)}`, { method: 'PUT', body: { name: names[ip] ?? '' } })
      toast('Nome salvo')
      reload()
    } catch (e) {
      toast((e as Error).message)
    }
  }

  return (
    <>
      <PageHead title="Aparelhos" accent="da casa" lede="Dê um nome para reconhecer fácil no log e na página Sites. O nome e os perfis seguem o aparelho pelo MAC, mesmo se o IP mudar.">
        <button className="btn btn-ghost" onClick={reload}>Atualizar</button>
        <button className="btn" onClick={prune} disabled={busy || !data?.length}>Limpar inativos</button>
      </PageHead>
      <ErrorNote error={error} />
      <UsageCard clients={present} />
      <div className="table-wrap appear" style={{ marginTop: 16 }}>
        {data && present.length === 0 ? <Empty title="Nenhum aparelho ainda">Eles aparecem assim que usarem este DNS.</Empty> : (
          <table>
            <thead><tr><th>IP</th><th>Nome</th><th /></tr></thead>
            <tbody>
              {present.map((c) => (
                <tr key={c.ip}>
                  <td className="num">
                    {c.ip}
                    {c.mac && <div className="dim" style={{ fontSize: 11.5, fontWeight: 400 }} title="Endereço físico do aparelho">MAC {c.mac}</div>}
                    <div className="dim" style={{ fontSize: 11.5, fontWeight: 400 }}>{lastSeen(c.last_seen_ms)}</div>
                  </td>
                  <td>
                    <input className="input" style={{ width: '100%', maxWidth: 280 }} placeholder="Ex: Celular da Ana" value={names[c.ip] ?? c.name ?? ''}
                      onChange={(e) => setNames({ ...names, [c.ip]: e.target.value })} onKeyDown={(e) => e.key === 'Enter' && save(c.ip)} aria-label={`Nome de ${c.ip}`} />
                  </td>
                  <td className="actions">
                    <div className="row" style={{ justifyContent: 'flex-end', gap: 6 }}>
                      <button className="btn btn-sm" onClick={() => save(c.ip)} disabled={names[c.ip] === undefined}>Salvar</button>
                      <button className="btn btn-sm btn-ghost" onClick={() => navigate('/log')}>Ver log</button>
                      <button className="btn btn-sm btn-ghost" onClick={() => remove(c)} aria-label={`Apagar ${c.ip}`}>Apagar</button>
                    </div>
                  </td>
                </tr>
              ))}
            </tbody>
          </table>
        )}
      </div>
    </>
  )
}

function lastSeen(ms: number | null): string {
  if (ms === null) return 'nunca usou o DNS'
  const h = Math.floor((Date.now() - ms) / 3_600_000)
  if (h < 1) return 'usado nesta hora'
  if (h < 24) return `usado há ${h} h`
  const d = Math.floor(h / 24)
  return d === 1 ? 'usado ontem' : `usado há ${d} dias`
}
