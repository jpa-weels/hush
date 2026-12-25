import { useEffect, useState } from 'react'
import { api, type CategoryCard, type CategoryService, type Client, type Group, type Schedule } from '../api'
import { Empty, ErrorNote, Seg, Switch, toast, useLoad } from '../components/ui'
import { clientLabel, useClients } from '../hooks'

/** Who a schedule names: a profile ("group:<id>") or a device IP. */
type Who = { clients: Client[]; groups: Group[] }
const whoLabel = (entry: string, who: Who) =>
  entry.startsWith('group:')
    ? (() => { const n = who.groups.find((g) => `group:${g.id}` === entry)?.name ?? t('(apagado)', '(deleted)', '(borrado)'); return t(`perfil ${n}`, `profile ${n}`, `perfil ${n}`) })()
    : clientLabel(entry, who.clients)
import { Icons } from '../icons'
import { ProfilesCard } from './Profiles'
import { t } from '../i18n'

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

const days = (): [number, string, string][] => [
  [1, t('S', 'M', 'L'), t('segunda', 'Monday', 'lunes')],
  [2, t('T', 'T', 'M'), t('terça', 'Tuesday', 'martes')],
  [3, t('Q', 'W', 'X'), t('quarta', 'Wednesday', 'miércoles')],
  [4, t('Q', 'T', 'J'), t('quinta', 'Thursday', 'jueves')],
  [5, t('S', 'F', 'V'), t('sexta', 'Friday', 'viernes')],
  [6, t('S', 'S', 'S'), t('sábado', 'Saturday', 'sábado')],
  [7, t('D', 'S', 'D'), t('domingo', 'Sunday', 'domingo')],
]
const short = (d: number) => [
  '',
  t('seg', 'Mon', 'lun'), t('ter', 'Tue', 'mar'), t('qua', 'Wed', 'mié'), t('qui', 'Thu', 'jue'),
  t('sex', 'Fri', 'vie'), t('sáb', 'Sat', 'sáb'), t('dom', 'Sun', 'dom'),
][d]

/** Today as 1 = Monday ... 7 = Sunday, in the browser's clock. */
const today = () => ((new Date().getDay() + 6) % 7) + 1

const WHOLE_DAY = (s: Schedule) => s.from === '00:00' && s.to === '24:00'

function devicesText(devices: string[], who: Who): string {
  if (devices.length === 0) return ''
  const names = devices.map((d) => whoLabel(d, who)).join(', ')
  return t(` · só ${names}`, ` · only ${names}`, ` · solo ${names}`)
}

function scheduleText(s: Schedule, who: Who): string {
  const when = WHOLE_DAY(s) ? t('o dia todo', 'all day', 'todo el día') : `${s.from}–${s.to}`
  const verb = s.action === 'allow' ? t('Libera', 'Allows', 'Permite') : t('Bloqueia', 'Blocks', 'Bloquea')
  return `${verb} ${when}, ${daysText(s.days)}${devicesText(s.devices, who)}`
}

function daysText(days: number[]): string {
  const d = [...days].sort()
  if (d.length === 7) return t('todos os dias', 'every day', 'todos los días')
  if (d.join() === '1,2,3,4,5') return t('seg a sex', 'Mon to Fri', 'lun a vie')
  if (d.join() === '6,7') return t('fim de semana', 'weekend', 'fin de semana')
  return d.map(short).join(', ')
}

/** "Liberado agora · bloqueia às 13:30", only for services with a schedule. */
/** `card`: said of the whole card ("Cartão bloqueado agora"). */
function nowText(s: CategoryService, scheduled: boolean, card = false): string | null {
  if (s.list || !scheduled) return null
  const state = s.blocked_now
    ? (card ? t('Cartão bloqueado agora', 'Card blocked now', 'Tarjeta bloqueada ahora') : t('Bloqueado agora', 'Blocked now', 'Bloqueado ahora'))
    : (card ? t('Cartão liberado agora', 'Card allowed now', 'Tarjeta permitida ahora') : t('Liberado agora', 'Allowed now', 'Permitido ahora'))
  if (!s.next_change) return state
  const day = s.next_change.weekday === today() ? '' : `${short(s.next_change.weekday)} `
  const time = s.next_change.time
  const next = s.blocked_now
    ? t(`libera ${day}às ${time}`, `allows ${day}at ${time}`, `permite ${day}a las ${time}`)
    : t(`bloqueia ${day}às ${time}`, `blocks ${day}at ${time}`, `bloquea ${day}a las ${time}`)
  return `${state} · ${next}`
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
      toast(safe
        ? `${what}: ${enabled ? t('ligado', 'on', 'activado') : t('desligado', 'off', 'desactivado')}`
        : enabled ? t(`${what} bloqueado`, `${what} blocked`, `${what} bloqueado`) : t(`${what} liberado`, `${what} allowed`, `${what} permitido`))
      if (enabled && services.some((s) => s.list)) toast(t('Baixando a lista. Pode levar um minuto.', 'Downloading the list. It may take a minute.', 'Descargando la lista. Puede tardar un minuto.'))
    } catch (e) {
      toast((e as Error).message)
    }
    cards.reload()
  }

  if (cards.error) return <ErrorNote error={cards.error} />
  if (!cards.data) return null
  if (cards.data.length === 0) return <Empty title={t('Nenhuma categoria', 'No categories', 'Ninguna categoría')}>{t('O catálogo veio vazio.', 'The catalog came back empty.', 'El catálogo llegó vacío.')}</Empty>

  const card = (c: CategoryCard, delay: number, wide = false) => {
    const on = c.services.filter((s) => s.enabled).length
    const all = on === c.services.length
    const anySched = c.schedules.length > 0 || c.services.some((s) => s.schedules.length > 0)
    const nowOn = c.services.filter((s) => s.blocked_now).length
    // Safe search does not block anything: its services are "ligados".
    const safeCard = c.services.every((s) => s.rewrite)
    const word = safeCard ? t('ligados', 'on', 'activados') : t('bloqueados', 'blocked', 'bloqueados')
    // The card's window shows once, here; a service line appears only for its own window.
    const free = c.services.filter((s) => !s.list && s.schedules.length === 0)
    const rep = c.schedules.length > 0 ? free.find((s) => s.enabled) ?? free[0] : undefined
    const repText = rep && nowText(rep, true, true)
    const cardNow = rep && repText ? { blocked: rep.blocked_now, text: repText } : null
    return (
      <section key={c.id} className={`card cat-card appear${wide ? ' cat-wide' : ''}`} style={{ '--d': `${delay}s` } as React.CSSProperties}>
        <header className="cat-head">
          <div>
            <h2 className="section" style={{ margin: 0 }}>{c.name}</h2>
            <p className="cat-about">
              {c.about}{' '}
              {anySched
                ? <strong>{t(`${nowOn} de ${c.services.length} ${word} agora`, `${nowOn} of ${c.services.length} ${word} now`, `${nowOn} de ${c.services.length} ${word} ahora`)}</strong>
                : on > 0 ? <strong>{t(`${on} de ${c.services.length} ${word}`, `${on} of ${c.services.length} ${word}`, `${on} de ${c.services.length} ${word}`)}</strong>
                : safeCard ? t('Nada ligado.', 'Nothing on.', 'Nada activado.') : t('Nada bloqueado.', 'Nothing blocked.', 'Nada bloqueado.')}
            </p>
            {c.schedules.map((s, k) => <p key={k} className="cat-sched-sum">{Icons.clock}{scheduleText(s, who)}</p>)}
            {cardNow && <div className={`cat-now ${cardNow.blocked ? 'blocked' : 'allowed'}`}>{cardNow.text}</div>}
          </div>
          <div className="cat-tools">
            <button type="button" className={`btn btn-sm btn-ghost cat-clock${c.schedules.length ? ' on' : ''}`} aria-label={t(`Horários de ${c.name}`, `Schedules for ${c.name}`, `Horarios de ${c.name}`)} title={t('Horários do cartão', 'Card schedules', 'Horarios de la tarjeta')}
              onClick={() => setEditing({ target: c.id, title: c.name, schedules: c.schedules, blocked: all ? true : on === 0 ? false : null, card: true, safe: c.services.every((x) => x.rewrite) })}>{Icons.clock}</button>
            <Switch tone="block" checked={all} onChange={() => set(c.services, !all, c.name)} label={all ? t(`Liberar todos de ${c.name}`, `Allow all of ${c.name}`, `Permitir todos de ${c.name}`) : t(`Bloquear todos de ${c.name}`, `Block all of ${c.name}`, `Bloquear todos de ${c.name}`)} />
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
                    {s.list
                      ? t('Lista com milhares de sites, atualizada sozinha. Aparece em Listas.', 'A list with thousands of sites, updated by itself. Shows in Lists.', 'Lista con miles de sitios, actualizada sola. Aparece en Listas.')
                      : s.rewrite ? t(`Troca ${s.domains.join(', ')} por ${s.rewrite}`, `Swaps ${s.domains.join(', ')} for ${s.rewrite}`, `Cambia ${s.domains.join(', ')} por ${s.rewrite}`) : s.domains.join(', ')}
                  </div>
                  {status && <div className={`cat-now ${s.blocked_now ? 'blocked' : 'allowed'}`}>{Icons.clock}{status}</div>}
                  {s.schedules.filter((x) => x.devices.length > 0).map((x, k) => <div key={k} className="cat-sched-sum">{Icons.clock}{scheduleText(x, who)}</div>)}
                </div>
                <div className="cat-tools">
                  {!s.list && (
                    <button type="button" className={`btn btn-sm btn-ghost cat-clock${s.schedules.length ? ' on' : ''}`} aria-label={t(`Horários de ${s.name}`, `Schedules for ${s.name}`, `Horarios de ${s.name}`)} title={t('Horários só deste serviço', 'Schedules for this service only', 'Horarios solo de este servicio')}
                      onClick={() => setEditing({ target: s.id, title: s.name, schedules: s.schedules, blocked: s.enabled, card: false, safe: !!s.rewrite })}>{Icons.clock}</button>
                  )}
                  <Switch tone="block" checked={s.enabled} onChange={(v) => set([s], v, s.name)} label={s.rewrite ? t(`Ligar ${s.name}`, `Turn on ${s.name}`, `Activar ${s.name}`) : t(`Bloquear ${s.name}`, `Block ${s.name}`, `Bloquear ${s.name}`)} />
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
        {t('Ligue um cartão para bloquear todos os serviços dele, ou ligue só os que quiser. No relógio você cria horários para liberar ou bloquear sozinho. Uma regra Liberar feita por você continua valendo.', 'Turn on a card to block all its services, or turn on only the ones you want. With the clock you create schedules to allow or block by themselves. An Allow rule you made still applies.', 'Activa una tarjeta para bloquear todos sus servicios, o activa solo los que quieras. Con el reloj creas horarios para permitir o bloquear solos. Una regla Permitir que hiciste sigue valiendo.')}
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
      toast(rows.length ? t(`Horários de ${editing.title} salvos`, `Schedules for ${editing.title} saved`, `Horarios de ${editing.title} guardados`) : t(`Horários de ${editing.title} apagados`, `Schedules for ${editing.title} deleted`, `Horarios de ${editing.title} borrados`))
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
        <h2 id="sched-title" className="section" style={{ marginTop: 0 }}>{t('Horários', 'Schedules', 'Horarios')} · {editing.title}</h2>
        <p className="dim" style={{ margin: '0 0 14px', fontSize: 13 }}>
          {editing.blocked === null
            ? t('Fora desses horários vale o botão de cada serviço.', "Outside these hours, each service's switch applies.", 'Fuera de estos horarios vale el interruptor de cada servicio.')
            : editing.blocked
              ? t('Fora desses horários vale o botão, que está em bloqueado.', 'Outside these hours the switch applies, and it is on blocked.', 'Fuera de estos horarios vale el interruptor, que está en bloqueado.')
              : t('Fora desses horários vale o botão, que está em liberado.', 'Outside these hours the switch applies, and it is on allowed.', 'Fuera de estos horarios vale el interruptor, que está en permitido.')}
          {editing.card
            ? t(' Vale para todos os serviços do cartão. Um horário no próprio serviço vence o do cartão.', " It applies to every service in the card. A schedule on the service itself wins over the card's.", ' Vale para todos los servicios de la tarjeta. Un horario en el propio servicio gana al de la tarjeta.')
            : t(' Este horário vence o do cartão.', " This schedule wins over the card's.", ' Este horario gana al de la tarjeta.')}
          {t(' Um horário que passa da meia-noite (22:00 às 07:00) termina no dia seguinte. Uma regra só para alguns aparelhos vence a regra para todos.', ' A schedule that goes past midnight (22:00 to 07:00) ends the next day. A rule for only some devices wins over the rule for everyone.', ' Un horario que pasa de la medianoche (22:00 a 07:00) termina al día siguiente. Una regla solo para algunos dispositivos gana a la regla para todos.')}
          {editing.safe && t(' Aqui, Bloquear liga a busca segura e Liberar desliga.', ' Here, Block turns safe search on and Allow turns it off.', ' Aquí, Bloquear activa la búsqueda segura y Permitir la desactiva.')}
        </p>
        {rows.length === 0 && <p className="dim" style={{ fontSize: 13 }}>{t('Nenhum horário ainda.', 'No schedules yet.', 'Aún no hay horarios.')}</p>}
        <div className="stack" style={{ gap: 10 }}>
          {rows.map((r, i) => (
            <div key={i} className="sched-row">
              <Seg label={t('Ação', 'Action', 'Acción')} value={r.action} onChange={(action) => change(i, { action })} options={[['allow', t('Liberar', 'Allow', 'Permitir')], ['block', t('Bloquear', 'Block', 'Bloquear')]]} />
              <div className="day-chips" role="group" aria-label={t('Dias da semana', 'Days of the week', 'Días de la semana')}>
                {days().map(([d, l, name]) => (
                  <button key={d} type="button" aria-pressed={r.days.includes(d)} aria-label={name} title={name} onClick={() => toggleDay(i, d)}>{l}</button>
                ))}
              </div>
              <div className="row" style={{ gap: 6, alignItems: 'center' }}>
                <label className="whole-day">
                  <input type="checkbox" checked={WHOLE_DAY(r)} onChange={(e) => change(i, e.target.checked ? { from: '00:00', to: '24:00' } : { from: '08:00', to: '18:00' })} />
                  {t('Dia inteiro', 'All day', 'Todo el día')}
                </label>
                {!WHOLE_DAY(r) && (
                  <>
                    <input className="input" type="time" value={r.from} aria-label={t('Início', 'Start', 'Inicio')} onChange={(e) => change(i, { from: e.target.value })} />
                    <span className="dim">{t('às', 'to', 'a')}</span>
                    <input className="input" type="time" value={r.to} aria-label={t('Fim', 'End', 'Fin')} onChange={(e) => change(i, { to: e.target.value })} />
                  </>
                )}
              </div>
              <DevicePicker value={r.devices} who={who} onChange={(devices) => change(i, { devices })} />
              <button type="button" className="btn btn-sm btn-ghost sched-del" aria-label={t('Remover horário', 'Remove schedule', 'Quitar horario')} onClick={() => setRows(rows.filter((_, k) => k !== i))}>{Icons.trash}</button>
            </div>
          ))}
        </div>
        <button type="button" className="btn btn-sm" style={{ marginTop: 12 }} onClick={add}>{Icons.plus}{t('Adicionar horário', 'Add schedule', 'Añadir horario')}</button>
        {error && <p className="error-text" role="alert" style={{ marginTop: 12 }}>{error}</p>}
        <div className="row" style={{ justifyContent: 'flex-end', marginTop: 18, gap: 8 }}>
          <button type="button" className="btn" onClick={onClose}>{t('Cancelar', 'Cancel', 'Cancelar')}</button>
          <button type="button" className="btn btn-solid" disabled={busy} onClick={save}>{Icons.check}{t('Salvar', 'Save', 'Guardar')}</button>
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
  const label = value.length === 0 ? t('Todos os aparelhos', 'All devices', 'Todos los dispositivos') : value.length === 1 ? whoLabel(value[0], who) : t(`${value.length} escolhidos`, `${value.length} chosen`, `${value.length} elegidos`)
  const toggle = (ip: string) => onChange(value.includes(ip) ? value.filter((x) => x !== ip) : [...value, ip])
  return (
    <div className="device-picker">
      <button type="button" className="btn btn-sm" aria-expanded={open} onClick={() => setOpen(!open)}>{Icons.clients}{label}</button>
      {open && (
        <div className="device-menu" role="group" aria-label={t('Aparelhos', 'Devices', 'Dispositivos')}>
          <label><input type="checkbox" checked={value.length === 0} onChange={() => onChange([])} />{t('Todos os aparelhos', 'All devices', 'Todos los dispositivos')}</label>
          {who.groups.map((g) => (
            <label key={g.id}>
              <input type="checkbox" checked={value.includes(`group:${g.id}`)} onChange={() => toggle(`group:${g.id}`)} />
              <span>{t(`Perfil ${g.name}`, `Profile ${g.name}`, `Perfil ${g.name}`)}</span><span className="dim">{g.devices.length === 1 ? t('1 aparelho', '1 device', '1 dispositivo') : t(`${g.devices.length} aparelhos`, `${g.devices.length} devices`, `${g.devices.length} dispositivos`)}</span>
            </label>
          ))}
          {ips.map((ip) => (
            <label key={ip}>
              <input type="checkbox" checked={value.includes(ip)} onChange={() => toggle(ip)} />
              <span>{clientLabel(ip, clients)}</span>{clientLabel(ip, clients) !== ip && <span className="dim">{ip}</span>}
            </label>
          ))}
          {ips.length === 0 && <p className="dim">{t('Nenhum aparelho usou o DNS ainda.', 'No device has used the DNS yet.', 'Ningún dispositivo ha usado el DNS aún.')}</p>}
          <p className="hint">{t('O aparelho é reconhecido pelo IP. Fixe o IP dele no roteador para a regra não mudar de aparelho. Perfis são criados na página Aparelhos.', 'The device is recognized by its IP. Fix its IP on the router so the rule does not move to another device. Profiles are created on the Devices page.', 'El dispositivo se reconoce por su IP. Fija su IP en el router para que la regla no pase a otro dispositivo. Los perfiles se crean en la página Dispositivos.')}</p>
          <button type="button" className="btn btn-sm" style={{ alignSelf: 'flex-end' }} onClick={() => setOpen(false)}>{Icons.check}{t('Pronto', 'Done', 'Listo')}</button>
        </div>
      )}
    </div>
  )
}
