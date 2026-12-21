import { useState, type FormEvent } from 'react'
import { api, type ListRow } from '../api'
import { Empty, ErrorNote, PageHead, Switch, toast, useLoad } from '../components/ui'
import { fmtAgo, fmtNum } from '../format'
import { Icons } from '../icons'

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
      toast(row.last_error ? 'Lista adicionada, mas não baixou' : `Lista adicionada com ${fmtNum(row.rule_count)} regras`)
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
      <PageHead title="Listas de" accent="bloqueio" lede="Listas públicas com milhares de domínios de anúncio e rastreamento. Elas se atualizam sozinhas todo dia.">
        <button className="btn" disabled={busy !== null} onClick={() => act('all', () => api<ListRow[]>('/lists/update-all', { method: 'POST' }).then(setData), 'Listas atualizadas')}>{Icons.refresh}Atualizar todas</button>
      </PageHead>
      <ErrorNote error={error} />
      <form className="card stack appear" style={{ marginBottom: 16 }} onSubmit={add}>
        <h2 className="section">Adicionar lista</h2>
        <div className="row" style={{ alignItems: 'flex-end' }}>
          <div className="field" style={{ flex: '1 1 180px' }}>
            <label htmlFor="ln">Nome</label>
            <input id="ln" className="input" value={name} onChange={(e) => setName(e.target.value)} placeholder="Ex: Minha lista" required />
          </div>
          <div className="field" style={{ flex: '3 1 320px' }}>
            <label htmlFor="lu">Endereço</label>
            <input id="lu" className="input" value={url} onChange={(e) => setUrl(e.target.value)} placeholder="https://..." required />
          </div>
          <button className="btn btn-solid" disabled={busy === 'add'}>{Icons.plus}{busy === 'add' ? 'Baixando...' : 'Adicionar'}</button>
        </div>
        {formError && <p className="error-text" role="alert">{formError}</p>}
        <p className="field"><span className="hint">Aceita arquivo hosts, um domínio por linha ou regras no formato ||dominio^.</span></p>
      </form>
      <div className="table-wrap appear" style={{ '--d': '0.1s' } as React.CSSProperties}>
        {data && data.length === 0 ? <Empty title="Nenhuma lista">Adicione uma lista acima.</Empty> : (
          <table>
            <thead><tr><th>Ativa</th><th>Lista</th><th>Regras</th><th>Atualizada</th><th /></tr></thead>
            <tbody>
              {data?.map((l) => (
                <tr key={l.id}>
                  <td><Switch checked={l.enabled} label={`Ativar ${l.name}`} onChange={(v) => act(`t${l.id}`, () => api(`/lists/${l.id}`, { method: 'PATCH', body: { enabled: v } }))} /></td>
                  <td>
                    <div style={{ fontWeight: 500 }}>{l.name}</div>
                    <div className="dim" style={{ fontSize: 12, wordBreak: 'break-all' }}>{l.url}</div>
                    {l.last_error && <div className="error-text" style={{ fontSize: 12, marginTop: 4 }}>{l.last_error}</div>}
                  </td>
                  <td className="num">{l.rule_count ? fmtNum(l.rule_count) : '—'}</td>
                  <td className="dim">{fmtAgo(l.last_updated)}</td>
                  <td className="actions">
                    <div className="row" style={{ justifyContent: 'flex-end', gap: 6 }}>
                      <button className="btn btn-sm" disabled={busy !== null} onClick={() => act(`u${l.id}`, () => api(`/lists/${l.id}/update`, { method: 'POST' }), 'Lista atualizada')}>{Icons.refresh}{busy === `u${l.id}` ? 'Baixando' : 'Atualizar'}</button>
                      <button className="btn btn-sm btn-ghost" aria-label={`Remover ${l.name}`} disabled={busy !== null} onClick={() => confirm(`Remover a lista ${l.name}?`) && act(`d${l.id}`, () => api(`/lists/${l.id}`, { method: 'DELETE' }), 'Lista removida')}>{Icons.trash}</button>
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
