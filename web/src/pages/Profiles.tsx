import { useEffect, useState } from 'react'
import { api, type Client, type Group } from '../api'
import { ErrorNote, toast, useLoad } from '../components/ui'
import { clientLabel } from '../hooks'
import { Icons } from '../icons'
import { t } from '../i18n'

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
    if (saved.data?.some((g) => g.id === rows[i].id) && !confirm(t(`Apagar o perfil ${rows[i].name}? As regras de horário que usam só ele também saem.`, `Delete the profile ${rows[i].name}? Schedule rules that use only it go away too.`, `¿Borrar el perfil ${rows[i].name}? Las reglas de horario que usan solo ese perfil también se van.`))) return
    setRows(rows.filter((_, k) => k !== i))
  }
  const save = async () => {
    setError(null)
    try {
      await api('/groups', { method: 'PUT', body: { groups: rows } })
      toast(t('Perfis salvos', 'Profiles saved', 'Perfiles guardados'))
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
          <h2 className="section" style={{ margin: 0 }}>{t('Perfis de aparelhos', 'Device profiles', 'Perfiles de dispositivos')}</h2>
          <p className="dim" style={{ margin: '4px 0 0', fontSize: 13 }}>{t('Junte aparelhos num perfil, como Crianças, e use o perfil nos horários das Categorias. Um aparelho novo que entra no perfil já segue as regras dele.', 'Group devices in a profile, like Kids, and use the profile in the Categories schedules. A new device added to the profile follows its rules right away.', 'Junta dispositivos en un perfil, como Niños, y usa el perfil en los horarios de las Categorías. Un dispositivo nuevo que entra al perfil ya sigue sus reglas.')}</p>
        </div>
        <div className="row" style={{ gap: 8 }}>
          <button className="btn btn-sm" onClick={() => setRows([...rows, { id: '', name: '', devices: [] }])}>{Icons.plus}{t('Novo perfil', 'New profile', 'Nuevo perfil')}</button>
          <button className="btn btn-sm btn-solid" disabled={!dirty} onClick={save}>{Icons.check}{t('Salvar perfis', 'Save profiles', 'Guardar perfiles')}</button>
        </div>
      </div>
      {error && <p className="error-text" role="alert">{error}</p>}
      {rows.length === 0 && <p className="dim" style={{ fontSize: 13 }}>{t('Nenhum perfil ainda.', 'No profiles yet.', 'Aún no hay perfiles.')}</p>}
      {rows.map((g, i) => (
        <div key={i} className="profile-row">
          <input className="input" style={{ width: 200 }} placeholder={t('Ex: Crianças', 'E.g. Kids', 'Ej: Niños')} value={g.name} aria-label={t('Nome do perfil', 'Profile name', 'Nombre del perfil')} onChange={(e) => change(i, { name: e.target.value })} />
          <div className="profile-devices" role="group" aria-label={t(`Aparelhos de ${g.name || 'novo perfil'}`, `Devices in ${g.name || 'new profile'}`, `Dispositivos de ${g.name || 'nuevo perfil'}`)}>
            {ips.length === 0 && <span className="dim">{t('Nenhum aparelho usou o DNS ainda.', 'No device has used the DNS yet.', 'Ningún dispositivo ha usado el DNS aún.')}</span>}
            {ips.map((ip) => (
              <button key={ip} type="button" aria-pressed={g.devices.includes(ip)} title={ip} onClick={() => toggle(i, ip)}>{clientLabel(ip, clients)}</button>
            ))}
          </div>
          <button className="btn btn-sm btn-ghost" aria-label={t(`Apagar perfil ${g.name}`, `Delete profile ${g.name}`, `Borrar perfil ${g.name}`)} onClick={() => remove(i)}>{Icons.trash}</button>
        </div>
      ))}
    </section>
  )
}
