import { api, type CategoryCard, type CategoryService } from '../api'
import { Empty, ErrorNote, Switch, toast, useLoad } from '../components/ui'

/** Four columns balanced by number of services; a card missing here goes to the shortest column. */
const COLUMNS = [['social'], ['shopping'], ['video', 'messages'], ['games', 'bets', 'adult']]

function columns(cards: CategoryCard[]): CategoryCard[][] {
  const cols = COLUMNS.map((ids) => ids.map((id) => cards.find((c) => c.id === id)).filter((c): c is CategoryCard => !!c))
  const size = (col: CategoryCard[]) => col.reduce((n, c) => n + c.services.length + 2, 0)
  for (const c of cards) {
    if (cols.some((col) => col.includes(c))) continue
    cols.reduce((a, b) => (size(b) < size(a) ? b : a)).push(c)
  }
  return cols
}

/** Regras > Categorias: one card per kind of site, a switch per card and per service. */
export function CategoriesTab() {
  const cards = useLoad(() => api<CategoryCard[]>('/categories'))

  const set = async (services: CategoryService[], enabled: boolean, what: string) => {
    const ids = new Set(services.map((s) => s.id))
    // The switches move at once; the reload confirms what the server saved.
    cards.setData((cards.data ?? []).map((c) => ({ ...c, services: c.services.map((s) => (ids.has(s.id) ? { ...s, enabled } : s)) })))
    try {
      await api('/categories', { method: 'PUT', body: { services: [...ids], enabled } })
      toast(enabled ? `${what} bloqueado` : `${what} liberado`)
      if (enabled && services.some((s) => s.list)) toast('Baixando a lista. Pode levar um minuto.')
    } catch (e) {
      toast((e as Error).message)
    }
    cards.reload()
  }

  if (cards.error) return <ErrorNote error={cards.error} />
  if (!cards.data) return null
  if (cards.data.length === 0) return <Empty title="Nenhuma categoria">O catálogo veio vazio.</Empty>

  return (
    <>
      <p className="dim" style={{ margin: '0 0 16px', fontSize: 13.5 }}>
        Ligue um cartão para bloquear todos os serviços dele, ou ligue só os que quiser. Uma regra Liberar feita por você continua valendo.
      </p>
      <div className="cat-grid">
        {columns(cards.data).map((col, ci) => (
          <div key={ci} className="cat-col">
            {col.map((c, i) => {
              const on = c.services.filter((s) => s.enabled).length
              const all = on === c.services.length
              return (
                <section key={c.id} className="card cat-card appear" style={{ '--d': `${0.05 * (ci + i)}s` } as React.CSSProperties}>
                  <header className="cat-head">
                    <div>
                      <h2 className="section" style={{ margin: 0 }}>{c.name}</h2>
                      <p className="cat-about">{c.about} {on > 0 ? <strong>{on} de {c.services.length} bloqueados</strong> : 'Nada bloqueado.'}</p>
                    </div>
                    <Switch tone="block" checked={all} onChange={() => set(c.services, !all, c.name)} label={`${all ? 'Liberar' : 'Bloquear'} todos de ${c.name}`} />
                  </header>
                  <ul className="cat-list">
                    {c.services.map((s) => (
                      <li key={s.id} className={s.enabled ? 'on' : undefined}>
                        <div style={{ minWidth: 0 }}>
                          <div className="cat-name">{s.name}</div>
                          <div className="cat-domains" title={s.domains.join(', ')}>
                            {s.list ? 'Lista com milhares de sites, atualizada sozinha. Aparece em Listas.' : s.domains.join(', ')}
                          </div>
                        </div>
                        <Switch tone="block" checked={s.enabled} onChange={(v) => set([s], v, s.name)} label={`Bloquear ${s.name}`} />
                      </li>
                    ))}
                  </ul>
                </section>
              )
            })}
          </div>
        ))}
      </div>
    </>
  )
}
