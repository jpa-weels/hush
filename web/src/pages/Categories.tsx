import { useEffect, useState } from 'react'
import { api, type CategoryCard, type CategoryService, type Schedule } from '../api'
import { Empty, ErrorNote, Seg, Switch, toast, useLoad } from '../components/ui'
import { Icons } from '../icons'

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

const DAYS: [number, string, string][] = [
  [1, 'S', 'segunda'], [2, 'T', 'terça'], [3, 'Q', 'quarta'], [4, 'Q', 'quinta'], [5, 'S', 'sexta'], [6, 'S', 'sábado'], [7, 'D', 'domingo'],
]
const SHORT = ['', 'seg', 'ter', 'qua', 'qui', 'sex', 'sáb', 'dom']

/** Today as 1 = Monday ... 7 = Sunday, in the browser's clock. */
const today = () => ((new Date().getDay() + 6) % 7) + 1

function daysText(days: number[]): string {
  const d = [...days].sort()
  if (d.length === 7) return 'todos os dias'
  if (d.join() === '1,2,3,4,5') return 'seg a sex'
  if (d.join() === '6,7') return 'fim de semana'
  return d.map((x) => SHORT[x]).join(', ')
}

/** "Liberado agora · bloqueia às 13:30", only for services with a schedule. */
function nowText(s: CategoryService, scheduled: boolean): string | null {
  if (s.list || !scheduled) return null
  const state = s.blocked_now ? 'Bloqueado agora' : 'Liberado agora'
  if (!s.next_change) return state
  const day = s.next_change.weekday === today() ? '' : `${SHORT[s.next_change.weekday]} `
  return `${state} · ${s.blocked_now ? 'libera' : 'bloqueia'} ${day}às ${s.next_change.time}`
}

/** `blocked`: the switch state; `null` for a card with only some services on. */
type Editing = { target: string; title: string; schedules: Schedule[]; blocked: boolean | null; card: boolean }

/** Regras > Categorias: one card per kind of site, a switch per card and per service, and time windows. */
export function CategoriesTab() {
  // Refreshes by itself so "Liberado agora" turns into "Bloqueado agora" when a window closes.
  const cards = useLoad(() => api<CategoryCard[]>('/categories'), [], 30000)
  const [editing, setEditing] = useState<Editing | null>(null)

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
        Ligue um cartão para bloquear todos os serviços dele, ou ligue só os que quiser. No relógio você cria horários para liberar ou bloquear sozinho. Uma regra Liberar feita por você continua valendo.
      </p>
      <div className="cat-grid">
        {columns(cards.data).map((col, ci) => (
          <div key={ci} className="cat-col">
            {col.map((c, i) => {
              const on = c.services.filter((s) => s.enabled).length
              const all = on === c.services.length
              const anySched = c.schedules.length > 0 || c.services.some((s) => s.schedules.length > 0)
              const nowOn = c.services.filter((s) => s.blocked_now).length
              // The card's window shows once, here; a service line appears only for its own window.
              const free = c.services.filter((s) => !s.list && s.schedules.length === 0)
              const rep = c.schedules.length > 0 ? free.find((s) => s.enabled) ?? free[0] : undefined
              const repText = rep && nowText(rep, true)
              const cardNow = rep && repText ? { blocked: rep.blocked_now, text: repText.replace('Bloqueado agora', 'Cartão bloqueado agora').replace('Liberado agora', 'Cartão liberado agora') } : null
              return (
                <section key={c.id} className="card cat-card appear" style={{ '--d': `${0.05 * (ci + i)}s` } as React.CSSProperties}>
                  <header className="cat-head">
                    <div>
                      <h2 className="section" style={{ margin: 0 }}>{c.name}</h2>
                      <p className="cat-about">
                        {c.about}{' '}
                        {anySched ? <strong>{nowOn} de {c.services.length} bloqueados agora</strong> : on > 0 ? <strong>{on} de {c.services.length} bloqueados</strong> : 'Nada bloqueado.'}
                      </p>
                      {c.schedules.length > 0 && <p className="cat-sched-sum">{Icons.clock}{c.schedules.map((s) => `${s.action === 'allow' ? 'Libera' : 'Bloqueia'} ${s.from}–${s.to}, ${daysText(s.days)}`).join(' · ')}</p>}
                      {cardNow && <div className={`cat-now ${cardNow.blocked ? 'blocked' : 'allowed'}`}>{cardNow.text}</div>}
                    </div>
                    <div className="cat-tools">
                      <button type="button" className={`btn btn-sm btn-ghost cat-clock${c.schedules.length ? ' on' : ''}`} aria-label={`Horários de ${c.name}`} title="Horários do cartão"
                        onClick={() => setEditing({ target: c.id, title: c.name, schedules: c.schedules, blocked: all ? true : on === 0 ? false : null, card: true })}>{Icons.clock}</button>
                      <Switch tone="block" checked={all} onChange={() => set(c.services, !all, c.name)} label={`${all ? 'Liberar' : 'Bloquear'} todos de ${c.name}`} />
                    </div>
                  </header>
                  <ul className="cat-list">
                    {c.services.map((s) => {
                      const status = nowText(s, s.schedules.length > 0)
                      return (
                        <li key={s.id} className={s.blocked_now ? 'on' : undefined}>
                          <div style={{ minWidth: 0 }}>
                            <div className="cat-name">{s.name}</div>
                            <div className="cat-domains" title={s.domains.join(', ')}>
                              {s.list ? 'Lista com milhares de sites, atualizada sozinha. Aparece em Listas.' : s.domains.join(', ')}
                            </div>
                            {status && <div className={`cat-now ${s.blocked_now ? 'blocked' : 'allowed'}`}>{Icons.clock}{status}</div>}
                          </div>
                          <div className="cat-tools">
                            {!s.list && (
                              <button type="button" className={`btn btn-sm btn-ghost cat-clock${s.schedules.length ? ' on' : ''}`} aria-label={`Horários de ${s.name}`} title="Horários só deste serviço"
                                onClick={() => setEditing({ target: s.id, title: s.name, schedules: s.schedules, blocked: s.enabled, card: false })}>{Icons.clock}</button>
                            )}
                            <Switch tone="block" checked={s.enabled} onChange={(v) => set([s], v, s.name)} label={`Bloquear ${s.name}`} />
                          </div>
                        </li>
                      )
                    })}
                  </ul>
                </section>
              )
            })}
          </div>
        ))}
      </div>
      {editing && <ScheduleEditor editing={editing} onClose={() => setEditing(null)} onSaved={() => { setEditing(null); cards.reload() }} />}
    </>
  )
}

function ScheduleEditor({ editing, onClose, onSaved }: { editing: Editing; onClose: () => void; onSaved: () => void }) {
  const [rows, setRows] = useState<Schedule[]>(editing.schedules.map((s) => ({ ...s, days: [...s.days] })))
  const [error, setError] = useState<string | null>(null)
  const [busy, setBusy] = useState(false)

  useEffect(() => {
    const esc = (e: KeyboardEvent) => e.key === 'Escape' && onClose()
    window.addEventListener('keydown', esc)
    return () => window.removeEventListener('keydown', esc)
  }, [onClose])

  const change = (i: number, patch: Partial<Schedule>) => setRows(rows.map((r, k) => (k === i ? { ...r, ...patch } : r)))
  const toggleDay = (i: number, d: number) => {
    const days = rows[i].days.includes(d) ? rows[i].days.filter((x) => x !== d) : [...rows[i].days, d]
    change(i, { days })
  }
  // A blocked card most likely wants a break; a released one, a curfew.
  const add = () => setRows([...rows, editing.blocked !== false
    ? { days: [1, 2, 3, 4, 5], from: '12:00', to: '13:30', action: 'allow' }
    : { days: [1, 2, 3, 4, 5, 6, 7], from: '22:00', to: '07:00', action: 'block' }])

  const save = async () => {
    setBusy(true)
    setError(null)
    try {
      await api('/categories/schedules', { method: 'PUT', body: { target: editing.target, schedules: rows } })
      toast(rows.length ? `Horários de ${editing.title} salvos` : `Horários de ${editing.title} apagados`)
      onSaved()
    } catch (e) {
      setError((e as Error).message)
    } finally {
      setBusy(false)
    }
  }

  return (
    <div className="modal-backdrop" onMouseDown={(e) => e.target === e.currentTarget && onClose()}>
      <div className="modal card" role="dialog" aria-modal="true" aria-labelledby="sched-title">
        <h2 id="sched-title" className="section" style={{ marginTop: 0 }}>Horários · {editing.title}</h2>
        <p className="dim" style={{ margin: '0 0 14px', fontSize: 13 }}>
          {editing.blocked === null ? 'Fora desses horários vale o botão de cada serviço.' : `Fora desses horários vale o botão, que está em ${editing.blocked ? 'bloqueado' : 'liberado'}.`}
          {editing.card ? ' Vale para todos os serviços do cartão. Um horário no próprio serviço vence o do cartão.' : ' Este horário vence o do cartão.'}
          {' '}Um horário que passa da meia-noite (22:00 às 07:00) termina no dia seguinte.
        </p>
        {rows.length === 0 && <p className="dim" style={{ fontSize: 13 }}>Nenhum horário ainda.</p>}
        <div className="stack" style={{ gap: 10 }}>
          {rows.map((r, i) => (
            <div key={i} className="sched-row">
              <Seg label="Ação" value={r.action} onChange={(action) => change(i, { action })} options={[['allow', 'Liberar'], ['block', 'Bloquear']]} />
              <div className="day-chips" role="group" aria-label="Dias da semana">
                {DAYS.map(([d, l, name]) => (
                  <button key={d} type="button" aria-pressed={r.days.includes(d)} aria-label={name} title={name} onClick={() => toggleDay(i, d)}>{l}</button>
                ))}
              </div>
              <div className="row" style={{ gap: 6, alignItems: 'center' }}>
                <input className="input" type="time" value={r.from} aria-label="Início" onChange={(e) => change(i, { from: e.target.value })} />
                <span className="dim">às</span>
                <input className="input" type="time" value={r.to} aria-label="Fim" onChange={(e) => change(i, { to: e.target.value })} />
              </div>
              <button type="button" className="btn btn-sm btn-ghost" aria-label="Remover horário" onClick={() => setRows(rows.filter((_, k) => k !== i))}>{Icons.trash}</button>
            </div>
          ))}
        </div>
        <button type="button" className="btn btn-sm" style={{ marginTop: 12 }} onClick={add}>{Icons.plus}Adicionar horário</button>
        {error && <p className="error-text" role="alert" style={{ marginTop: 12 }}>{error}</p>}
        <div className="row" style={{ justifyContent: 'flex-end', marginTop: 18, gap: 8 }}>
          <button type="button" className="btn" onClick={onClose}>Cancelar</button>
          <button type="button" className="btn btn-solid" disabled={busy} onClick={save}>{Icons.check}Salvar</button>
        </div>
      </div>
    </div>
  )
}
