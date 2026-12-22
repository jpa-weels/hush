import { useEffect, useState } from 'react'
import { api, type Client, type Group } from '../api'
import { ErrorNote, toast, useLoad } from '../components/ui'
import { clientLabel } from '../hooks'
import { Icons } from '../icons'

/** Regras > Categorias > Perfis de aparelhos: named sets of devices used by the Categorias schedules. */
export function ProfilesCard({ clients, onSaved }: { clients: Client[]; onSaved?: () => void }) {
  const saved = useLoad(() => api<Group[]>('/groups'))
  const [rows, setRows] = useState<Group[] | null>(null)
  const [error, setError] = useState<string | null>(null)
  useEffect(() => {
    if (saved.data) setRows(saved.data.map((g) => ({ ...g, devices: [...g.devices] })))
  }, [saved.data])

  if (!rows) return <ErrorNote error={saved.error} />
  const dirty = JSON.stringify(rows) !== JSON.stringify(saved.data)
  const change = (i: number, patch: Partial<Group>) => setRows(rows.map((g, k) => (k === i ? { ...g, ...patch } : g)))
  const toggle = (i: number, ip: string) => {
    const d = rows[i].devices
    change(i, { devices: d.includes(ip) ? d.filter((x) => x !== ip) : [...d, ip] })
  }
  const remove = (i: number) => {
    if (saved.data?.some((g) => g.id === rows[i].id) && !confirm(`Apagar o perfil ${rows[i].name}? As regras de horário que usam só ele também saem.`)) return
    setRows(rows.filter((_, k) => k !== i))
  }
  const save = async () => {
    setError(null)
    try {
      await api('/groups', { method: 'PUT', body: { groups: rows } })
      toast('Perfis salvos')
      saved.reload()
      onSaved?.()
    } catch (e) {
      setError((e as Error).message)
    }
  }
  // Devices that left the list stay visible in the profiles that have them.
  const ips = [...new Set([...clients.map((c) => c.ip), ...rows.flatMap((g) => g.devices)])]

  return (
    <section className="card stack appear" style={{ marginBottom: 14 }}>
      <div className="row" style={{ justifyContent: 'space-between', alignItems: 'flex-start' }}>
        <div>
          <h2 className="section" style={{ margin: 0 }}>Perfis de aparelhos</h2>
          <p className="dim" style={{ margin: '4px 0 0', fontSize: 13 }}>Junte aparelhos num perfil, como Crianças, e use o perfil nos horários das Categorias. Um aparelho novo que entra no perfil já segue as regras dele.</p>
        </div>
        <div className="row" style={{ gap: 8 }}>
          <button className="btn btn-sm" onClick={() => setRows([...rows, { id: '', name: '', devices: [] }])}>{Icons.plus}Novo perfil</button>
          <button className="btn btn-sm btn-solid" disabled={!dirty} onClick={save}>{Icons.check}Salvar perfis</button>
        </div>
      </div>
      {error && <p className="error-text" role="alert">{error}</p>}
      {rows.length === 0 && <p className="dim" style={{ fontSize: 13 }}>Nenhum perfil ainda.</p>}
      {rows.map((g, i) => (
        <div key={i} className="profile-row">
          <input className="input" style={{ width: 200 }} placeholder="Ex: Crianças" value={g.name} aria-label="Nome do perfil" onChange={(e) => change(i, { name: e.target.value })} />
          <div className="profile-devices" role="group" aria-label={`Aparelhos de ${g.name || 'novo perfil'}`}>
            {ips.length === 0 && <span className="dim">Nenhum aparelho usou o DNS ainda.</span>}
            {ips.map((ip) => (
              <button key={ip} type="button" aria-pressed={g.devices.includes(ip)} title={ip} onClick={() => toggle(i, ip)}>{clientLabel(ip, clients)}</button>
            ))}
          </div>
          <button className="btn btn-sm btn-ghost" aria-label={`Apagar perfil ${g.name}`} onClick={() => remove(i)}>{Icons.trash}</button>
        </div>
      ))}
    </section>
  )
}
