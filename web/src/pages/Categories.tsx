import { useEffect, useState } from 'react'
import { api, type CategoryCard, type CategoryService, type Client, type Group, type Schedule } from '../api'
import { Empty, ErrorNote, Seg, Switch, toast, useLoad } from '../components/ui'
import { clientLabel, useClients } from '../hooks'

/** Who a schedule names: a profile ("group:<id>") or a device IP. */
type Who = { clients: Client[]; groups: Group[] }
const whoLabel = (entry: string, who: Who) =>
  entry.startsWith('group:') ? `perfil ${who.groups.find((g) => `group:${g.id}` === entry)?.name ?? '(apagado)'}` : clientLabel(entry, who.clients)
import { Icons } from '../icons'
import { ProfilesCard } from './Profiles'

/** Four columns balanced by number of services; a card missing here goes to the shortest column. */
const COLUMNS = [['social'], ['shopping'], ['video', 'messages'], ['games', 'bets', 'adult']]
/** Wide cards side by side above the columns. */
const TOP = ['safesearch', 'bypass']

function columns(cards: CategoryCard[]): CategoryCard[][] {
  const cols = COLUMNS.map((ids) => ids.map((id) => cards.find((c) => c.id === id)).filter((c): c is CategoryCard => !!c))
  const size = (col: CategoryCard[]) => col.reduce((n, c) => n + c.services.length + 2, 0)
  for (const c of cards) {
    if (TOP.includes(c.id) || cols.some((col) => col.includes(c))) continue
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

const WHOLE_DAY = (s: Schedule) => s.from === '00:00' && s.to === '24:00'

function devicesText(devices: string[], who: Who): string {
  if (devices.length === 0) return ''
  return ` · só ${devices.map((d) => whoLabel(d, who)).join(', ')}`
}

function scheduleText(s: Schedule, who: Who): string {
  const when = WHOLE_DAY(s) ? 'o dia todo' : `${s.from}–${s.to}`
  return `${s.action === 'allow' ? 'Libera' : 'Bloqueia'} ${when}, ${daysText(s.days)}${devicesText(s.devices, who)}`
}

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
type Editing = { target: string; title: string; schedules: Schedule[]; blocked: boolean | null; card: boolean; safe?: boolean }

/** Regras > Categorias: one card per kind of site, a switch per card and per service, and time windows. */
export function CategoriesTab() {
  // Refreshes by itself so "Liberado agora" turns into "Bloqueado agora" when a window closes.
  const cards = useLoad(() => api<CategoryCard[]>('/categories'), [], 30000)
  const [editing, setEditing] = useState<Editing | null>(null)
  const clients = useClients()
  const groupsLoad = useLoad(() => api<Group[]>('/groups'))
  const groups = groupsLoad.data ?? []
  const who: Who = { clients, groups }

  const set = async (services: CategoryService[], enabled: boolean, what: string) => {
    const ids = new Set(services.map((s) => s.id))
    // The switches move at once; the reload confirms what the server saved.
    cards.setData((cards.data ?? []).map((c) => ({ ...c, services: c.services.map((s) => (ids.has(s.id) ? { ...s, enabled } : s)) })))
    try {
      await api('/categories', { method: 'PUT', body: { services: [...ids], enabled } })
      const safe = services.every((s) => s.rewrite)
      toast(safe ? `${what}: ${enabled ? 'ligado' : 'desligado'}` : enabled ? `${what} bloqueado` : `${what} liberado`)
      if (enabled && services.some((s) => s.list)) toast('Baixando a lista. Pode levar um minuto.')
    } catch (e) {
      toast((e as Error).message)
    }
    cards.reload()
  }

  if (cards.error) return <ErrorNote error={cards.error} />
  if (!cards.data) return null
  if (cards.data.length === 0) return <Empty title="Nenhuma categoria">O catálogo veio vazio.</Empty>

  const card = (c: CategoryCard, delay: number, wide = false) => {
    const on = c.services.filter((s) => s.enabled).length
    const all = on === c.services.length
    const anySched = c.schedules.length > 0 || c.services.some((s) => s.schedules.length > 0)
    const nowOn = c.services.filter((s) => s.blocked_now).length
    // Safe search does not block anything: its services are "ligados".
    const word = c.services.every((s) => s.rewrite) ? 'ligados' : 'bloqueados'
    // The card's window shows once, here; a service line appears only for its own window.
    const free = c.services.filter((s) => !s.list && s.schedules.length === 0)
    const rep = c.schedules.length > 0 ? free.find((s) => s.enabled) ?? free[0] : undefined
    const repText = rep && nowText(rep, true)
    const cardNow = rep && repText ? { blocked: rep.blocked_now, text: repText.replace('Bloqueado agora', 'Cartão bloqueado agora').replace('Liberado agora', 'Cartão liberado agora') } : null
    return (
      <section key={c.id} className={`card cat-card appear${wide ? ' cat-wide' : ''}`} style={{ '--d': `${delay}s` } as React.CSSProperties}>
        <header className="cat-head">
          <div>
            <h2 className="section" style={{ margin: 0 }}>{c.name}</h2>
            <p className="cat-about">
              {c.about}{' '}
              {anySched ? <strong>{nowOn} de {c.services.length} {word} agora</strong> : on > 0 ? <strong>{on} de {c.services.length} {word}</strong> : word === 'ligados' ? 'Nada ligado.' : 'Nada bloqueado.'}
            </p>
            {c.schedules.map((s, k) => <p key={k} className="cat-sched-sum">{Icons.clock}{scheduleText(s, who)}</p>)}
            {cardNow && <div className={`cat-now ${cardNow.blocked ? 'blocked' : 'allowed'}`}>{cardNow.text}</div>}
          </div>
          <div className="cat-tools">
            <button type="button" className={`btn btn-sm btn-ghost cat-clock${c.schedules.length ? ' on' : ''}`} aria-label={`Horários de ${c.name}`} title="Horários do cartão"
              onClick={() => setEditing({ target: c.id, title: c.name, schedules: c.schedules, blocked: all ? true : on === 0 ? false : null, card: true, safe: c.services.every((x) => x.rewrite) })}>{Icons.clock}</button>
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
                    {s.list ? 'Lista com milhares de sites, atualizada sozinha. Aparece em Listas.' : s.rewrite ? `Troca ${s.domains.join(', ')} por ${s.rewrite}` : s.domains.join(', ')}
                  </div>
                  {status && <div className={`cat-now ${s.blocked_now ? 'blocked' : 'allowed'}`}>{Icons.clock}{status}</div>}
                  {s.schedules.filter((x) => x.devices.length > 0).map((x, k) => <div key={k} className="cat-sched-sum">{Icons.clock}{scheduleText(x, who)}</div>)}
                </div>
                <div className="cat-tools">
                  {!s.list && (
                    <button type="button" className={`btn btn-sm btn-ghost cat-clock${s.schedules.length ? ' on' : ''}`} aria-label={`Horários de ${s.name}`} title="Horários só deste serviço"
                      onClick={() => setEditing({ target: s.id, title: s.name, schedules: s.schedules, blocked: s.enabled, card: false, safe: !!s.rewrite })}>{Icons.clock}</button>
                  )}
                  <Switch tone="block" checked={s.enabled} onChange={(v) => set([s], v, s.name)} label={`${s.rewrite ? 'Ligar' : 'Bloquear'} ${s.name}`} />
                </div>
              </li>
            )
          })}
        </ul>
      </section>
    )
  }

  return (
    <>
      <p className="dim" style={{ margin: '0 0 16px', fontSize: 13.5 }}>
        Ligue um cartão para bloquear todos os serviços dele, ou ligue só os que quiser. No relógio você cria horários para liberar ou bloquear sozinho. Uma regra Liberar feita por você continua valendo.
      </p>
      <ProfilesCard clients={clients} onSaved={() => { groupsLoad.reload(); cards.reload() }} />
      <div className="cat-top">
        {TOP.map((id) => cards.data?.find((c) => c.id === id)).filter((c): c is CategoryCard => !!c).map((c, i) => card(c, 0.05 * i, true))}
      </div>
      <div className="cat-grid">
        {columns(cards.data).map((col, ci) => (
          <div key={ci} className="cat-col">
            {col.map((c, i) => card(c, 0.05 * (ci + i + 1)))}
          </div>
        ))}
      </div>
      {editing && <ScheduleEditor editing={editing} who={who} onClose={() => setEditing(null)} onSaved={() => { setEditing(null); cards.reload() }} />}
    </>
  )
}

function ScheduleEditor({ editing, who, onClose, onSaved }: { editing: Editing; who: Who; onClose: () => void; onSaved: () => void }) {
  const [rows, setRows] = useState<Schedule[]>(editing.schedules.map((s) => ({ ...s, days: [...s.days], devices: [...(s.devices ?? [])] })))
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
    ? { days: [1, 2, 3, 4, 5], from: '12:00', to: '13:30', action: 'allow', devices: [] }
    : { days: [1, 2, 3, 4, 5, 6, 7], from: '22:00', to: '07:00', action: 'block', devices: [] }])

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
          {' '}Um horário que passa da meia-noite (22:00 às 07:00) termina no dia seguinte. Uma regra só para alguns aparelhos vence a regra para todos.
          {editing.safe && ' Aqui, Bloquear liga a busca segura e Liberar desliga.'}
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
                <label className="whole-day">
                  <input type="checkbox" checked={WHOLE_DAY(r)} onChange={(e) => change(i, e.target.checked ? { from: '00:00', to: '24:00' } : { from: '08:00', to: '18:00' })} />
                  Dia inteiro
                </label>
                {!WHOLE_DAY(r) && (
                  <>
                    <input className="input" type="time" value={r.from} aria-label="Início" onChange={(e) => change(i, { from: e.target.value })} />
                    <span className="dim">às</span>
                    <input className="input" type="time" value={r.to} aria-label="Fim" onChange={(e) => change(i, { to: e.target.value })} />
                  </>
                )}
              </div>
              <DevicePicker value={r.devices} who={who} onChange={(devices) => change(i, { devices })} />
              <button type="button" className="btn btn-sm btn-ghost sched-del" aria-label="Remover horário" onClick={() => setRows(rows.filter((_, k) => k !== i))}>{Icons.trash}</button>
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

/** "Todos os aparelhos" or a chosen few, from the Aparelhos list. */
function DevicePicker({ value, who, onChange }: { value: string[]; who: Who; onChange: (v: string[]) => void }) {
  const [open, setOpen] = useState(false)
  const clients = who.clients
  // A device chosen before may have left the Aparelhos list: keep showing it.
  const ips = [...new Set([...clients.map((c) => c.ip), ...value.filter((v) => !v.startsWith('group:'))])]
  const label = value.length === 0 ? 'Todos os aparelhos' : value.length === 1 ? whoLabel(value[0], who) : `${value.length} escolhidos`
  const toggle = (ip: string) => onChange(value.includes(ip) ? value.filter((x) => x !== ip) : [...value, ip])
  return (
    <div className="device-picker">
      <button type="button" className="btn btn-sm" aria-expanded={open} onClick={() => setOpen(!open)}>{Icons.clients}{label}</button>
      {open && (
        <div className="device-menu" role="group" aria-label="Aparelhos">
          <label><input type="checkbox" checked={value.length === 0} onChange={() => onChange([])} />Todos os aparelhos</label>
          {who.groups.map((g) => (
            <label key={g.id}>
              <input type="checkbox" checked={value.includes(`group:${g.id}`)} onChange={() => toggle(`group:${g.id}`)} />
              <span>Perfil {g.name}</span><span className="dim">{g.devices.length} aparelho{g.devices.length === 1 ? '' : 's'}</span>
            </label>
          ))}
          {ips.map((ip) => (
            <label key={ip}>
              <input type="checkbox" checked={value.includes(ip)} onChange={() => toggle(ip)} />
              <span>{clientLabel(ip, clients)}</span>{clientLabel(ip, clients) !== ip && <span className="dim">{ip}</span>}
            </label>
          ))}
          {ips.length === 0 && <p className="dim">Nenhum aparelho usou o DNS ainda.</p>}
          <p className="hint">O aparelho é reconhecido pelo IP. Fixe o IP dele no roteador para a regra não mudar de aparelho. Perfis são criados na página Aparelhos.</p>
          <button type="button" className="btn btn-sm" style={{ alignSelf: 'flex-end' }} onClick={() => setOpen(false)}>{Icons.check}Pronto</button>
        </div>
      )}
    </div>
  )
}
