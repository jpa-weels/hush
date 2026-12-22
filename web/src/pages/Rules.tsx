import { useState, type FormEvent } from 'react'
import { api, addRule, type Rule } from '../api'
import { Empty, ErrorNote, PageHead, Pager, Seg, toast, useLoad, usePager } from '../components/ui'
import { fmtDateTime } from '../format'
import { CategoriesTab } from './Categories'
import { Icons } from '../icons'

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
      toast(kind === 'block' ? `${r.domain} bloqueado` : `${r.domain} liberado`)
      setDomain('')
      reload()
    } catch (err) {
      setFormError((err as Error).message)
    }
  }
  const remove = async (r: Rule) => {
    try {
      await api(`/rules/${r.id}`, { method: 'DELETE' })
      toast('Regra removida')
      reload()
    } catch (e) {
      toast((e as Error).message)
    }
  }
  const rows = (data ?? []).filter((r) => filter === 'all' || r.kind === filter)
  const pager = usePager(rows, 'rules')

  return (
    <>
      <PageHead title="Suas" accent="regras" lede="Bloqueie ou libere domínios na mão. Vale também para todos os subdomínios. Liberar sempre vence.">
        <Seg label="Aba" value={tab} onChange={setTab} options={[['rules', 'Domínios'], ['categories', 'Categorias']]} />
      </PageHead>
      {tab === 'categories' ? <CategoriesTab /> : <>
      <ErrorNote error={error} />
      <form className="card stack appear" style={{ marginBottom: 16 }} onSubmit={add}>
        <div className="row" style={{ alignItems: 'flex-end' }}>
          <Seg label="Tipo de regra" value={kind} onChange={setKind} options={[['block', 'Bloquear'], ['allow', 'Liberar']]} />
          <input className="input" style={{ flex: '1 1 260px' }} placeholder="Ex: anuncios.exemplo.com" value={domain} onChange={(e) => setDomain(e.target.value)} aria-label="Domínio" required />
          <button className={`btn ${kind === 'block' ? 'btn-block' : 'btn-solid'}`}>{kind === 'block' ? Icons.block : Icons.check}{kind === 'block' ? 'Bloquear' : 'Liberar'}</button>
        </div>
        {formError && <p className="error-text" role="alert">{formError}</p>}
      </form>
      <div className="row" style={{ marginBottom: 12 }}>
        <Seg label="Mostrar" value={filter} onChange={setFilter} options={[['all', 'Todas'], ['block', 'Bloqueadas'], ['allow', 'Liberadas']]} />
      </div>
      <div className="table-wrap appear" style={{ '--d': '0.1s' } as React.CSSProperties}>
        {rows.length === 0 ? <Empty title="Nenhuma regra ainda">Adicione um domínio acima, ou bloqueie direto pelo Realtime e pela página Sites.</Empty> : (
          <table>
            <thead><tr><th>Domínio</th><th>Regra</th><th>Criada</th><th /></tr></thead>
            <tbody>
              {pager.slice.map((r) => (
                <tr key={r.id}>
                  <td className="domain">{r.domain}</td>
                  <td>{r.kind === 'block' ? <span className="tag tag-blocked">{Icons.block}Bloquear</span> : <span className="tag tag-allowed">{Icons.check}Liberar</span>}</td>
                  <td className="dim">{fmtDateTime(r.created)}</td>
                  <td className="actions"><button className="btn btn-sm btn-ghost" onClick={() => remove(r)} aria-label={`Remover regra de ${r.domain}`}>{Icons.trash}Remover</button></td>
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
