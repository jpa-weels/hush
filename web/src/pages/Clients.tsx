import { useState } from 'react'
import { api, type Client } from '../api'
import { Empty, ErrorNote, PageHead, toast, useLoad } from '../components/ui'
import { navigate } from '../router'

export function ClientsPage() {
  const { data, error, reload } = useLoad(() => api<Client[]>('/clients'))
  const [names, setNames] = useState<Record<string, string>>({})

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
      <PageHead title="Aparelhos" accent="da casa" lede="Cada aparelho aparece pelo IP. Dê um nome para reconhecer fácil no log e na página Sites." />
      <ErrorNote error={error} />
      <div className="table-wrap appear">
        {data && data.length === 0 ? <Empty title="Nenhum aparelho ainda">Eles aparecem assim que usarem este DNS.</Empty> : (
          <table>
            <thead><tr><th>IP</th><th>Nome</th><th /></tr></thead>
            <tbody>
              {data?.map((c) => (
                <tr key={c.ip}>
                  <td className="num">{c.ip}</td>
                  <td>
                    <input className="input" style={{ width: '100%', maxWidth: 280 }} placeholder="Ex: Celular da Ana" value={names[c.ip] ?? c.name ?? ''}
                      onChange={(e) => setNames({ ...names, [c.ip]: e.target.value })} onKeyDown={(e) => e.key === 'Enter' && save(c.ip)} aria-label={`Nome de ${c.ip}`} />
                  </td>
                  <td className="actions">
                    <div className="row" style={{ justifyContent: 'flex-end', gap: 6 }}>
                      <button className="btn btn-sm" onClick={() => save(c.ip)} disabled={names[c.ip] === undefined}>Salvar</button>
                      <button className="btn btn-sm btn-ghost" onClick={() => navigate('/log')}>Ver log</button>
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
