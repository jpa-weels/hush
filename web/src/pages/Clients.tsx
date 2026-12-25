import { useState } from 'react'
import { api, type Client } from '../api'
import { Empty, ErrorNote, PageHead, toast, useLoad } from '../components/ui'
import { navigate } from '../router'
import { UsageCard } from './Usage'
import { t } from '../i18n'

export function ClientsPage() {
  const { data, error, reload } = useLoad(() => api<Client[]>('/clients'))
  // devices away from the network keep their name under the MAC; they show up again when they come back
  const present = (data ?? []).filter((c) => !c.ip.startsWith('mac:'))
  const [names, setNames] = useState<Record<string, string>>({})

  const [busy, setBusy] = useState(false)

  const remove = async (c: Client) => {
    const who = c.name ? `${c.name} (${c.ip})` : c.ip
    if (!confirm(t(`Apagar ${who} da lista? Se ele voltar a usar este DNS, aparece de novo.`, `Remove ${who} from the list? If it uses this DNS again, it shows up again.`, `¿Quitar ${who} de la lista? Si vuelve a usar este DNS, aparece de nuevo.`))) return
    try {
      await api(`/clients/${encodeURIComponent(c.ip)}`, { method: 'DELETE' })
      toast(t('Aparelho apagado', 'Device removed', 'Dispositivo quitado'))
      reload()
    } catch (e) {
      toast((e as Error).message)
    }
  }

  const prune = async () => {
    if (!confirm(t('Deixar só os aparelhos que usaram este DNS nas últimas 24 horas? Os outros saem da lista, com os nomes. Se voltarem a usar, aparecem de novo.', 'Keep only the devices that used this DNS in the last 24 hours? The others leave the list, with their names. If they use it again, they show up again.', '¿Dejar solo los dispositivos que usaron este DNS en las últimas 24 horas? Los demás salen de la lista, con sus nombres. Si lo vuelven a usar, aparecen de nuevo.'))) return
    setBusy(true)
    try {
      const r = await api<{ removed: number }>('/clients/prune', { method: 'POST' })
      toast(r.removed === 0 ? t('Todos estão ativos', 'All are active', 'Todos están activos') : r.removed === 1 ? t('1 aparelho saiu da lista', '1 device left the list', '1 dispositivo salió de la lista') : t(`${r.removed} aparelhos saíram da lista`, `${r.removed} devices left the list`, `${r.removed} dispositivos salieron de la lista`))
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
      toast(t('Nome salvo', 'Name saved', 'Nombre guardado'))
      reload()
    } catch (e) {
      toast((e as Error).message)
    }
  }

  return (
    <>
      <PageHead title={t('Aparelhos', 'Devices', 'Dispositivos')} accent={t('da casa', 'at home', 'de la casa')} lede={t('Dê um nome para reconhecer fácil no log e na página Sites. O nome e os perfis seguem o aparelho pelo MAC, mesmo se o IP mudar.', 'Give it a name to spot it easily in the log and on the Sites page. The name and profiles follow the device by its MAC, even if the IP changes.', 'Ponle un nombre para reconocerlo fácil en el registro y en la página Sitios. El nombre y los perfiles siguen al dispositivo por su MAC, aunque cambie la IP.')}>
        <button className="btn btn-ghost" onClick={reload}>{t('Atualizar', 'Refresh', 'Actualizar')}</button>
        <button className="btn" onClick={prune} disabled={busy || !data?.length}>{t('Limpar inativos', 'Clear inactive', 'Quitar inactivos')}</button>
      </PageHead>
      <ErrorNote error={error} />
      <UsageCard clients={present} />
      <div className="table-wrap appear" style={{ marginTop: 16 }}>
        {data && present.length === 0 ? <Empty title={t('Nenhum aparelho ainda', 'No devices yet', 'Aún no hay dispositivos')}>{t('Eles aparecem assim que usarem este DNS.', 'They show up as soon as they use this DNS.', 'Aparecen en cuanto usen este DNS.')}</Empty> : (
          <table>
            <thead><tr><th>IP</th><th>{t('Nome', 'Name', 'Nombre')}</th><th /></tr></thead>
            <tbody>
              {present.map((c) => (
                <tr key={c.ip}>
                  <td className="num">
                    {c.ip}
                    {c.mac && <div className="dim" style={{ fontSize: 11.5, fontWeight: 400 }} title={t('Endereço físico do aparelho', 'Physical address of the device', 'Dirección física del dispositivo')}>MAC {c.mac}</div>}
                    <div className="dim" style={{ fontSize: 11.5, fontWeight: 400 }}>{lastSeen(c.last_seen_ms)}</div>
                  </td>
                  <td>
                    <input className="input" style={{ width: '100%', maxWidth: 280 }} placeholder={t('Ex: Celular da Ana', "E.g. Ana's phone", 'Ej: Celular de Ana')} value={names[c.ip] ?? c.name ?? ''}
                      onChange={(e) => setNames({ ...names, [c.ip]: e.target.value })} onKeyDown={(e) => e.key === 'Enter' && save(c.ip)} aria-label={t(`Nome de ${c.ip}`, `Name of ${c.ip}`, `Nombre de ${c.ip}`)} />
                  </td>
                  <td className="actions">
                    <div className="row" style={{ justifyContent: 'flex-end', gap: 6 }}>
                      <button className="btn btn-sm" onClick={() => save(c.ip)} disabled={names[c.ip] === undefined}>{t('Salvar', 'Save', 'Guardar')}</button>
                      <button className="btn btn-sm btn-ghost" onClick={() => navigate('/log')}>{t('Ver log', 'See log', 'Ver registro')}</button>
                      <button className="btn btn-sm btn-ghost" onClick={() => remove(c)} aria-label={t(`Apagar ${c.ip}`, `Remove ${c.ip}`, `Quitar ${c.ip}`)}>{t('Apagar', 'Remove', 'Quitar')}</button>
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
  if (ms === null) return t('nunca usou o DNS', 'never used the DNS', 'nunca usó el DNS')
  const h = Math.floor((Date.now() - ms) / 3_600_000)
  if (h < 1) return t('usado nesta hora', 'used this hour', 'usado en esta hora')
  if (h < 24) return t(`usado há ${h} h`, `used ${h} h ago`, `usado hace ${h} h`)
  const d = Math.floor(h / 24)
  return d === 1 ? t('usado ontem', 'used yesterday', 'usado ayer') : t(`usado há ${d} dias`, `used ${d} days ago`, `usado hace ${d} días`)
}
