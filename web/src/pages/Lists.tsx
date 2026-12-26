import { useState, type FormEvent } from 'react'
import { api, type ListRow } from '../api'
import { Empty, ErrorNote, PageHead, Switch, toast, useLoad } from '../components/ui'
import { fmtAgo, fmtNum } from '../format'
import { Icons } from '../icons'
import { t } from '../i18n'

export function ListsPage() {
  const { data, error, reload, setData } = useLoad(() => api<ListRow[]>('/lists'))
  const [name, setName] = useState('')
  const [url, setUrl] = useState('')
  const [busy, setBusy] = useState<string | null>(null)
  const [formError, setFormError] = useState<string | null>(null)

  const add = async (e: FormEvent) => {
    e.preventDefault()
    setBusy('add')
    setFormError(null)
    try {
      const row = await api<ListRow>('/lists', { method: 'POST', body: { name, url } })
      toast(row.last_error ? t('Lista adicionada, mas não baixou', 'List added, but it did not download', 'Lista añadida, pero no se descargó') : t(`Lista adicionada com ${fmtNum(row.rule_count)} regras`, `List added with ${fmtNum(row.rule_count)} rules`, `Lista añadida con ${fmtNum(row.rule_count)} reglas`))
      setName('')
      setUrl('')
      reload()
    } catch (err) {
      setFormError((err as Error).message)
    } finally {
      setBusy(null)
    }
  }

  const act = async (key: string, fn: () => Promise<unknown>, msg?: string) => {
    setBusy(key)
    try {
      await fn()
      if (msg) toast(msg)
      await reload()
    } catch (e) {
      toast((e as Error).message)
    } finally {
      setBusy(null)
    }
  }

  return (
    <>
      <PageHead title={t('Listas de', 'Block', 'Listas de')} accent={t('bloqueio', 'lists', 'bloqueo')} lede={t('Listas públicas com milhares de domínios de anúncio e rastreamento. Elas se atualizam sozinhas todo dia.', 'Public lists with thousands of ad and tracking domains. They update themselves every day.', 'Listas públicas con miles de dominios de anuncios y rastreo. Se actualizan solas todos los días.')}>
        <button className="btn" disabled={busy !== null} onClick={() => act('all', () => api<ListRow[]>('/lists/update-all', { method: 'POST' }).then(setData), t('Listas atualizadas', 'Lists updated', 'Listas actualizadas'))}>{Icons.refresh}{t('Atualizar todas', 'Update all', 'Actualizar todas')}</button>
      </PageHead>
      <ErrorNote error={error} />
      <form className="card stack appear" style={{ marginBottom: 16 }} onSubmit={add}>
        <h2 className="section">{t('Adicionar lista', 'Add a list', 'Añadir lista')}</h2>
        <div className="row" style={{ alignItems: 'flex-end' }}>
          <div className="field" style={{ flex: '1 1 180px' }}>
            <label htmlFor="ln">{t('Nome', 'Name', 'Nombre')}</label>
            <input id="ln" className="input" value={name} onChange={(e) => setName(e.target.value)} placeholder={t('Ex: Minha lista', 'E.g. My list', 'Ej: Mi lista')} required />
          </div>
          <div className="field" style={{ flex: '3 1 320px' }}>
            <label htmlFor="lu">{t('Endereço', 'Address', 'Dirección')}</label>
            <input id="lu" className="input" value={url} onChange={(e) => setUrl(e.target.value)} placeholder="https://..." required />
          </div>
          <button className="btn btn-solid" disabled={busy === 'add'}>{Icons.plus}{busy === 'add' ? t('Baixando...', 'Downloading...', 'Descargando...') : t('Adicionar', 'Add', 'Añadir')}</button>
        </div>
        {formError && <p className="error-text" role="alert">{formError}</p>}
        <p className="field"><span className="hint">{t('Aceita arquivo hosts, um domínio por linha ou regras no formato ||dominio^.', 'Accepts a hosts file, one domain per line or rules in the ||domain^ format.', 'Acepta archivo hosts, un dominio por línea o reglas en el formato ||dominio^.')}</span></p>
      </form>
      <div className="table-wrap appear" style={{ '--d': '0.1s' } as React.CSSProperties}>
        {data && data.length === 0 ? <Empty title={t('Nenhuma lista', 'No lists', 'Ninguna lista')}>{t('Adicione uma lista acima.', 'Add a list above.', 'Añade una lista arriba.')}</Empty> : (
          <table>
            <thead><tr><th>{t('Ativa', 'On', 'Activa')}</th><th>{t('Lista', 'List', 'Lista')}</th><th>{t('Regras', 'Rules', 'Reglas')}</th><th>{t('Atualizada', 'Updated', 'Actualizada')}</th><th /></tr></thead>
            <tbody>
              {data?.map((l) => (
                <tr key={l.id}>
                  <td><Switch checked={l.enabled} label={t(`Ativar ${l.name}`, `Turn on ${l.name}`, `Activar ${l.name}`)} onChange={(v) => act(`t${l.id}`, () => api(`/lists/${l.id}`, { method: 'PATCH', body: { enabled: v } }))} /></td>
                  <td>
                    <div style={{ fontWeight: 500 }}>{l.name}</div>
                    <div className="dim" style={{ fontSize: 12, wordBreak: 'break-all' }}>{l.url}</div>
                    {l.last_error && <div className="error-text" style={{ fontSize: 12, marginTop: 4 }}>{l.last_error}</div>}
                  </td>
                  <td className="num">
                    {l.rule_count ? fmtNum(l.rule_count) : '—'}
                    {l.in_use != null && (
                      <div className="dim" style={{ fontSize: 12, fontWeight: 400, marginTop: 2, whiteSpace: 'nowrap' }} title={l.enabled ? t('Sites que ela bloqueia e que nenhuma lista ligada antes dela já bloqueava', 'Sites it blocks that no list turned on before it already blocked', 'Sitios que bloquea y que ninguna lista activada antes ya bloqueaba') : t('Sites novos que ela bloquearia se você ligar', 'New sites it would block if you turn it on', 'Sitios nuevos que bloquearía si la activas')}>
                        {l.enabled ? t(`${fmtNum(l.in_use)} em uso`, `${fmtNum(l.in_use)} in use`, `${fmtNum(l.in_use)} en uso`) : t(`+${fmtNum(l.in_use)} se ligar`, `+${fmtNum(l.in_use)} if on`, `+${fmtNum(l.in_use)} si la activas`)}
                      </div>
                    )}
                  </td>
                  <td className="dim">{fmtAgo(l.last_updated)}</td>
                  <td className="actions">
                    <div className="row" style={{ justifyContent: 'flex-end', gap: 6 }}>
                      <button className="btn btn-sm" disabled={busy !== null} onClick={() => act(`u${l.id}`, () => api(`/lists/${l.id}/update`, { method: 'POST' }), t('Lista atualizada', 'List updated', 'Lista actualizada'))}>{Icons.refresh}{busy === `u${l.id}` ? t('Baixando', 'Downloading', 'Descargando') : t('Atualizar', 'Update', 'Actualizar')}</button>
                      <button className="btn btn-sm btn-ghost" aria-label={t(`Remover ${l.name}`, `Remove ${l.name}`, `Quitar ${l.name}`)} disabled={busy !== null} onClick={() => confirm(t(`Remover a lista ${l.name}?`, `Remove the list ${l.name}?`, `¿Quitar la lista ${l.name}?`)) && act(`d${l.id}`, () => api(`/lists/${l.id}`, { method: 'DELETE' }), t('Lista removida', 'List removed', 'Lista quitada'))}>{Icons.trash}</button>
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
