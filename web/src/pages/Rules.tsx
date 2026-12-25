import { useState, type FormEvent } from 'react'
import { api, addRule, type Rule } from '../api'
import { Empty, ErrorNote, PageHead, Pager, Seg, toast, useLoad, usePager } from '../components/ui'
import { fmtDateTime } from '../format'
import { CategoriesTab } from './Categories'
import { Icons } from '../icons'
import { t } from '../i18n'

export function RulesPage() {
  const { data, error, reload } = useLoad(() => api<Rule[]>('/rules'))
  const [kind, setKind] = useState<'block' | 'allow'>('block')
  const [domain, setDomain] = useState('')
  const [formError, setFormError] = useState<string | null>(null)
  const [filter, setFilter] = useState<'all' | 'block' | 'allow'>('all')
  const [tab, setTab] = useState<'rules' | 'categories'>('rules')

  const add = async (e: FormEvent) => {
    e.preventDefault()
    setFormError(null)
    try {
      const r = await addRule(kind, domain)
      toast(kind === 'block' ? t(`${r.domain} bloqueado`, `${r.domain} blocked`, `${r.domain} bloqueado`) : t(`${r.domain} liberado`, `${r.domain} allowed`, `${r.domain} permitido`))
      setDomain('')
      reload()
    } catch (err) {
      setFormError((err as Error).message)
    }
  }
  const remove = async (r: Rule) => {
    try {
      await api(`/rules/${r.id}`, { method: 'DELETE' })
      toast(t('Regra removida', 'Rule removed', 'Regla quitada'))
      reload()
    } catch (e) {
      toast((e as Error).message)
    }
  }
  const rows = (data ?? []).filter((r) => filter === 'all' || r.kind === filter)
  const pager = usePager(rows, 'rules')

  return (
    <>
      <PageHead title={t('Suas', 'Your', 'Tus')} accent={t('regras', 'rules', 'reglas')} lede={t('Bloqueie ou libere domínios na mão. Vale também para todos os subdomínios. Liberar sempre vence.', 'Block or allow domains by hand. It also applies to every subdomain. Allow always wins.', 'Bloquea o permite dominios a mano. También vale para todos los subdominios. Permitir siempre gana.')}>
        <Seg label={t('Aba', 'Tab', 'Pestaña')} value={tab} onChange={setTab} options={[['rules', t('Domínios', 'Domains', 'Dominios')], ['categories', t('Categorias', 'Categories', 'Categorías')]]} />
      </PageHead>
      {tab === 'categories' ? <CategoriesTab /> : <>
      <ErrorNote error={error} />
      <form className="card stack appear" style={{ marginBottom: 16 }} onSubmit={add}>
        <div className="row" style={{ alignItems: 'flex-end' }}>
          <Seg label={t('Tipo de regra', 'Rule type', 'Tipo de regla')} value={kind} onChange={setKind} options={[['block', t('Bloquear', 'Block', 'Bloquear')], ['allow', t('Liberar', 'Allow', 'Permitir')]]} />
          <input className="input" style={{ flex: '1 1 260px' }} placeholder={t('Ex: anuncios.exemplo.com', 'E.g. ads.example.com', 'Ej: anuncios.ejemplo.com')} value={domain} onChange={(e) => setDomain(e.target.value)} aria-label={t('Domínio', 'Domain', 'Dominio')} required />
          <button className={`btn ${kind === 'block' ? 'btn-block' : 'btn-solid'}`}>{kind === 'block' ? Icons.block : Icons.check}{kind === 'block' ? t('Bloquear', 'Block', 'Bloquear') : t('Liberar', 'Allow', 'Permitir')}</button>
        </div>
        {formError && <p className="error-text" role="alert">{formError}</p>}
      </form>
      <div className="row" style={{ marginBottom: 12 }}>
        <Seg label={t('Mostrar', 'Show', 'Mostrar')} value={filter} onChange={setFilter} options={[['all', t('Todas', 'All', 'Todas')], ['block', t('Bloqueadas', 'Blocked', 'Bloqueadas')], ['allow', t('Liberadas', 'Allowed', 'Permitidas')]]} />
      </div>
      <div className="table-wrap appear" style={{ '--d': '0.1s' } as React.CSSProperties}>
        {rows.length === 0 ? <Empty title={t('Nenhuma regra ainda', 'No rules yet', 'Aún no hay reglas')}>{t('Adicione um domínio acima, ou bloqueie direto pelo Realtime e pela página Sites.', 'Add a domain above, or block straight from Realtime and the Sites page.', 'Añade un dominio arriba, o bloquea directo desde Realtime y la página Sitios.')}</Empty> : (
          <table>
            <thead><tr><th>{t('Domínio', 'Domain', 'Dominio')}</th><th>{t('Regra', 'Rule', 'Regla')}</th><th>{t('Criada', 'Created', 'Creada')}</th><th /></tr></thead>
            <tbody>
              {pager.slice.map((r) => (
                <tr key={r.id}>
                  <td className="domain">{r.domain}</td>
                  <td>{r.kind === 'block' ? <span className="tag tag-blocked">{Icons.block}{t('Bloquear', 'Block', 'Bloquear')}</span> : <span className="tag tag-allowed">{Icons.check}{t('Liberar', 'Allow', 'Permitir')}</span>}</td>
                  <td className="dim">{fmtDateTime(r.created)}</td>
                  <td className="actions"><button className="btn btn-sm btn-ghost" onClick={() => remove(r)} aria-label={t(`Remover regra de ${r.domain}`, `Remove rule for ${r.domain}`, `Quitar regla de ${r.domain}`)}>{Icons.trash}{t('Remover', 'Remove', 'Quitar')}</button></td>
                </tr>
              ))}
            </tbody>
          </table>
        )}
      </div>
      <Pager pager={pager} />
      </>}
    </>
  )
}
