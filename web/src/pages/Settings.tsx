import { useEffect, useRef, useState } from 'react'
import { api, type AiInfo, type AiSpent, type Settings } from '../api'
import { fmtDateTime, fmtNum } from '../format'
import { ErrorNote, LangPicker, PageHead, Seg, Switch, toast, useLoad } from '../components/ui'
import { getLang, locale, t } from '../i18n'
import { Icons } from '../icons'
import { PasswordInput } from './Auth'

type Tab = 'general' | 'security' | 'history' | 'ai' | 'backup'
const tabs = (): [Tab, string][] => [
  ['general', t('Geral', 'General', 'General')],
  ['security', t('Segurança', 'Security', 'Seguridad')],
  ['history', t('Histórico', 'History', 'Historial')],
  ['ai', t('Análise por IA', 'AI review', 'Análisis con IA')],
  ['backup', t('Backup', 'Backup', 'Copia de seguridad')],
]
/** A tab with a single card: not stretched across the whole page. */
const ONE: React.CSSProperties = { maxWidth: 760 }

const TIMEZONES: [number, string][] = [
  [-120, 'Fernando de Noronha (UTC-2)'],
  [-180, 'Brasília (UTC-3)'],
  [-240, 'Amazonas, Mato Grosso, Rondônia, Roraima (UTC-4)'],
  [-300, 'Acre (UTC-5)'],
  [0, 'UTC'],
]

export function SettingsPage() {
  const { data, error } = useLoad(() => api<Settings>('/settings'))
  const [s, setS] = useState<Settings | null>(null)
  const [nets, setNets] = useState('')
  const [saveError, setSaveError] = useState<string | null>(null)
  /** The AI card hands its own save here, so the Salvar at the top saves it too. */
  const saveAi = useRef<(() => Promise<boolean>) | null>(null)
  const [tab, setTab] = useState<Tab>('general')

  useEffect(() => {
    if (data) {
      setS(data)
      setNets(data.allowed_nets.join('\n'))
    }
  }, [data])
  if (!s) return <><PageHead title={t('Configurações', 'Settings', 'Configuración')} /><ErrorNote error={error} /></>

  const num = (v: string) => Math.max(0, Math.floor(Number(v) || 0))
  const save = async () => {
    const next = { ...s, allowed_nets: nets.split(/[\s,]+/).map((x) => x.trim()).filter(Boolean) }
    try {
      await api('/settings', { method: 'PUT', body: next })
      setSaveError(null)
    } catch (e) {
      setSaveError((e as Error).message)
      return
    }
    // the AI card shows its own error, if any
    if (saveAi.current && !(await saveAi.current())) return
    toast(t('Configurações salvas', 'Settings saved', 'Configuración guardada'))
  }

  const clearHistory = async () => {
    if (!confirm(t('Apagar todo o histórico? Some tudo do Realtime, da Dashboard, do Automático e do Uso por aparelho. Não dá para desfazer.', 'Delete the whole history? Everything in Realtime, the Dashboard, Automatic and Usage by device goes away. This cannot be undone.', '¿Borrar todo el historial? Se va todo de Realtime, la Dashboard, Automático y Uso por dispositivo. No se puede deshacer.'))) return
    try {
      await api('/history', { method: 'DELETE' })
      toast(t('Histórico apagado', 'History deleted', 'Historial borrado'))
    } catch (e) {
      setSaveError((e as Error).message)
    }
  }

  return (
    <>
      <PageHead title={t('Ajustes do', 'Server', 'Ajustes del')} accent={t('servidor', 'settings', 'servidor')} lede={t('Ajustes do servidor. O padrão já serve para a maioria das casas.', 'Server settings. The defaults work for most homes.', 'Ajustes del servidor. Lo predeterminado sirve para la mayoría de las casas.')}>
        <Seg label={t('Aba', 'Tab', 'Pestaña')} value={tab} onChange={setTab} options={tabs()} />
        <button className="btn btn-solid" onClick={save}>{Icons.check}{t('Salvar', 'Save', 'Guardar')}</button>
      </PageHead>
      <ErrorNote error={saveError} />
      {/* every tab stays mounted, so what was typed in one survives a visit to another */}
      <div className="appear" hidden={tab !== 'general'} style={{ ...ONE, marginTop: saveError ? 14 : 0 }}>
        <LanguageCard />
      </div>
      <div className="grid grid-2 appear" hidden={tab !== 'security'} style={{ marginTop: saveError ? 14 : 0 }}>
        <PasswordCard />
        <div className="card stack">
          <h2 className="section">{t('Bloqueio', 'Blocking', 'Bloqueo')}</h2>
          <div className="field">
            <label>{t('Resposta para domínio bloqueado', 'Answer for a blocked domain', 'Respuesta para dominio bloqueado')}</label>
            <Seg label={t('Resposta', 'Answer', 'Respuesta')} value={s.blocking_mode} onChange={(blocking_mode) => setS({ ...s, blocking_mode })} options={[['null_ip', t('Endereço vazio (0.0.0.0)', 'Empty address (0.0.0.0)', 'Dirección vacía (0.0.0.0)')], ['nxdomain', t('Domínio não existe', 'Domain does not exist', 'El dominio no existe')]]} />
            <span className="hint">{t('Endereço vazio é mais rápido e os apps não ficam tentando de novo.', 'Empty address is faster and apps do not keep retrying.', 'La dirección vacía es más rápida y las apps no se quedan reintentando.')}</span>
          </div>
          <div className="field">
            <label htmlFor="iv">{t('Atualizar listas a cada (horas)', 'Update lists every (hours)', 'Actualizar listas cada (horas)')}</label>
            <input id="iv" className="input num" type="number" min={1} value={s.list_interval_h} onChange={(e) => setS({ ...s, list_interval_h: num(e.target.value) })} />
          </div>
          <div className="field">
            <label htmlFor="tz">{t('Fuso horário dos horários de Categorias', 'Time zone for the Categories schedules', 'Zona horaria de los horarios de Categorías')}</label>
            <select id="tz" className="select" value={s.tz_offset_min} onChange={(e) => setS({ ...s, tz_offset_min: Number(e.target.value) })}>
              {TIMEZONES.map(([v, l]) => <option key={v} value={v}>{l}</option>)}
            </select>
            <span className="hint">{t('O bloqueio e a liberação por horário seguem este relógio.', 'Blocking and allowing by schedule follow this clock.', 'El bloqueo y el permiso por horario siguen este reloj.')}</span>
          </div>
        </div>
        <div className="card stack">
          <h2 className="section">{t('Segurança', 'Security', 'Seguridad')}</h2>
          <div className="field">
            <label htmlFor="nets">{t('Faixas de IP que podem usar o DNS', 'IP ranges that may use the DNS', 'Rangos de IP que pueden usar el DNS')}</label>
            <textarea id="nets" className="input" style={{ height: 150, padding: 10, fontFamily: 'ui-monospace, monospace', fontSize: 12.5 }} value={nets} onChange={(e) => setNets(e.target.value)} />
            <span className="hint">{t('Uma por linha. O padrão cobre só a rede da casa, para ninguém de fora usar seu servidor.', 'One per line. The default covers only the home network, so no outsider uses your server.', 'Uno por línea. Lo predeterminado cubre solo la red de la casa, para que nadie de afuera use tu servidor.')}</span>
          </div>
          <div className="field">
            <label htmlFor="rl">{t('Limite por aparelho (consultas a cada 10 segundos)', 'Limit per device (queries every 10 seconds)', 'Límite por dispositivo (consultas cada 10 segundos)')}</label>
            <input id="rl" className="input num" type="number" min={1} value={s.rate_limit} onChange={(e) => setS({ ...s, rate_limit: num(e.target.value) })} />
          </div>
        </div>
      </div>
      <div className="appear" hidden={tab !== 'history'} style={ONE}>
        <div className="card stack">
          <h2 className="section">{t('Histórico', 'History', 'Historial')}</h2>
          <div className="field">
            <label htmlFor="rd">{t('Guardar consultas por (dias)', 'Keep queries for (days)', 'Guardar consultas por (días)')}</label>
            <input id="rd" className="input num" type="number" min={1} value={s.retention_days} onChange={(e) => setS({ ...s, retention_days: num(e.target.value) })} />
          </div>
          <div className="field">
            <label>{t('Janela da página Sites (segundos antes e depois)', 'Sites page window (seconds before and after)', 'Ventana de la página Sitios (segundos antes y después)')}</label>
            <div className="row">
              <input className="input num" style={{ width: 90 }} type="number" min={0} aria-label={t('Segundos antes', 'Seconds before', 'Segundos antes')} value={s.sites_window[0]} onChange={(e) => setS({ ...s, sites_window: [num(e.target.value), s.sites_window[1]] })} />
              <input className="input num" style={{ width: 90 }} type="number" min={1} aria-label={t('Segundos depois', 'Seconds after', 'Segundos después')} value={s.sites_window[1]} onChange={(e) => setS({ ...s, sites_window: [s.sites_window[0], num(e.target.value)] })} />
            </div>
            <span className="hint">{t('Tudo o que o aparelho pediu nesse intervalo conta como parte do site.', 'Everything the device asked for in this interval counts as part of the site.', 'Todo lo que pidió el dispositivo en ese intervalo cuenta como parte del sitio.')}</span>
          </div>
          <div className="field">
            <div>
              <button type="button" className="btn btn-block" onClick={clearHistory}>{Icons.trash}{t('Limpar histórico', 'Clear history', 'Borrar historial')}</button>
            </div>
            <span className="hint">{t('Apaga as consultas guardadas e os números da Dashboard. Regras, listas e aparelhos continuam.', 'Deletes the saved queries and the Dashboard numbers. Rules, lists and devices stay.', 'Borra las consultas guardadas y los números de la Dashboard. Reglas, listas y dispositivos siguen.')}</span>
          </div>
        </div>
      </div>
      <div className="appear" hidden={tab !== 'ai'} style={ONE}>
        <AiCard saveRef={saveAi} />
      </div>
      <div className="appear" hidden={tab !== 'backup'} style={ONE}>
        <BackupCard />
      </div>
    </>
  )
}

/** Own form and button: changing the password never mixes with the server settings. */
function PasswordCard() {
  const [current, setCurrent] = useState('')
  const [next, setNext] = useState('')
  const [again, setAgain] = useState('')
  const [busy, setBusy] = useState(false)
  const [err, setErr] = useState<string | null>(null)

  const submit = async (e: React.FormEvent) => {
    e.preventDefault()
    if (next.length < 8) return setErr(t('A nova senha precisa ter pelo menos 8 caracteres', 'The new password needs at least 8 characters', 'La nueva contraseña necesita al menos 8 caracteres'))
    if (next !== again) return setErr(t('As duas senhas novas não são iguais', 'The two new passwords are not the same', 'Las dos contraseñas nuevas no son iguales'))
    setBusy(true)
    try {
      await api('/auth/password', { method: 'POST', body: { current, new: next } })
      setErr(null)
      setCurrent(''); setNext(''); setAgain('')
      toast(t('Senha trocada. Outros aparelhos vão precisar entrar de novo', 'Password changed. Other devices will need to sign in again', 'Contraseña cambiada. Los otros dispositivos tendrán que entrar de nuevo'))
    } catch (e) {
      setErr((e as Error).message)
    } finally {
      setBusy(false)
    }
  }

  return (
    <form className="card stack" onSubmit={submit}>
      <h2 className="section">{t('Senha do painel', 'Panel password', 'Contraseña del panel')}</h2>
      <ErrorNote error={err} />
      <div className="field">
        <label htmlFor="pw-cur">{t('Senha atual', 'Current password', 'Contraseña actual')}</label>
        <input id="pw-cur" className="input" type="password" autoComplete="current-password" value={current} onChange={(e) => setCurrent(e.target.value)} required />
      </div>
      <div className="field">
        <label htmlFor="pw-new">{t('Nova senha', 'New password', 'Nueva contraseña')}</label>
        <input id="pw-new" className="input" type="password" autoComplete="new-password" minLength={8} value={next} onChange={(e) => setNext(e.target.value)} required />
      </div>
      <div className="field">
        <label htmlFor="pw-again">{t('Repita a nova senha', 'Repeat the new password', 'Repite la nueva contraseña')}</label>
        <input id="pw-again" className="input" type="password" autoComplete="new-password" minLength={8} value={again} onChange={(e) => setAgain(e.target.value)} required />
        <span className="hint">{t('Pelo menos 8 caracteres. Os outros aparelhos saem do painel e entram com a senha nova.', 'At least 8 characters. Other devices leave the panel and sign in with the new password.', 'Al menos 8 caracteres. Los otros dispositivos salen del panel y entran con la contraseña nueva.')}</span>
      </div>
      <div><button className="btn btn-solid" disabled={busy}>{Icons.check}{t('Trocar senha', 'Change password', 'Cambiar contraseña')}</button></div>
    </form>
  )
}

/** Configurações > Geral: the install's language. Saves right away, for everyone. */
function LanguageCard() {
  return (
    <div className="card stack">
      <h2 className="section">{t('Idioma', 'Language', 'Idioma')}</h2>
      <div className="field">
        <LangPicker />
        <span className="hint">{t(
          'Vale para todo mundo que usa este painel. Muda na hora, sem precisar do Salvar.',
          'Applies to everyone who uses this panel. Changes right away, no need to Save.',
          'Vale para todos los que usan este panel. Cambia al instante, sin necesidad de Guardar.',
        )}</span>
      </div>
    </div>
  )
}

const money = (currency: 'BRL' | 'USD', v: number) =>
  new Intl.NumberFormat(locale(), { style: 'currency', currency, minimumFractionDigits: 2, maximumFractionDigits: 4 }).format(v)

/** OpenAI. Saved by the Salvar at the top of the page; the switch saves on its own.
 *  The saved key never comes back, only its ends. */
function AiCard({ saveRef }: { saveRef: React.MutableRefObject<(() => Promise<boolean>) | null> }) {
  const info = useLoad(() => api<AiInfo>('/ai'))
  const [enabled, setEnabled] = useState(false)
  const [model, setModel] = useState('')
  const [key, setKey] = useState('')
  const [models, setModels] = useState<string[]>([])
  const [modelsNote, setModelsNote] = useState<string | null>(null)
  const [busy, setBusy] = useState(false)
  const [err, setErr] = useState<string | null>(null)

  const loadModels = async () => {
    try {
      const r = await api<{ models: string[] }>('/ai/models')
      setModels(r.models)
      setModelsNote(r.models.length ? null : t('A conta não devolveu nenhum modelo de texto.', 'The account returned no text model.', 'La cuenta no devolvió ningún modelo de texto.'))
    } catch (e) {
      setModelsNote((e as Error).message)
    }
  }

  useEffect(() => {
    if (!info.data) return
    setEnabled(info.data.enabled)
    setModel(info.data.model)
    if (info.data.key_set) loadModels()
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [info.data])

  /** Saves key and model. Returns false (and shows why) when it fails. */
  const save = async (on = enabled): Promise<boolean> => {
    const body: Record<string, unknown> = { enabled: on, model }
    if (key.trim()) body.api_key = key.trim()
    try {
      await api('/ai', { method: 'PUT', body })
      setErr(null)
      setKey('')
      info.reload()
      return true
    } catch (e) {
      setErr((e as Error).message)
      return false
    }
  }
  saveRef.current = () => save()

  const submit = async (e: React.FormEvent) => {
    e.preventDefault()
    if (await save()) toast(t('Configurações salvas', 'Settings saved', 'Configuración guardada'))
  }

  /** The switch saves right away; only the on/off changes, the rest waits for Salvar. */
  const toggle = async (on: boolean) => {
    setEnabled(on)
    setBusy(true)
    try {
      await api('/ai', { method: 'PUT', body: { enabled: on, model: info.data?.model || model } })
      setErr(null)
      toast(on ? t('IA ligada', 'AI on', 'IA activada') : t('IA desligada', 'AI off', 'IA desactivada'))
      info.reload()
    } catch (e) {
      setEnabled(!on)
      setErr((e as Error).message)
    } finally {
      setBusy(false)
    }
  }
  const removeKey = async () => {
    if (!confirm(t('Apagar a chave da OpenAI? A IA para de analisar.', 'Delete the OpenAI key? The AI stops reviewing.', '¿Borrar la clave de OpenAI? La IA deja de analizar.'))) return
    await api('/ai', { method: 'PUT', body: { enabled: false, model, api_key: '' } }).catch((e) => setErr(e.message))
    setModels([])
    info.reload()
  }
  const clearVerdicts = async () => {
    if (!confirm(t('Apagar todas as análises da IA? Os domínios voltam a ser analisados quando aparecerem de novo.', 'Delete all AI reviews? The domains are reviewed again when they show up again.', '¿Borrar todos los análisis de la IA? Los dominios se vuelven a analizar cuando aparezcan de nuevo.'))) return
    await api('/ai/verdicts', { method: 'DELETE' }).catch((e) => setErr(e.message))
    toast(t('Análises da IA apagadas', 'AI reviews deleted', 'Análisis de la IA borrados'))
    info.reload()
  }

  const d = info.data
  return (
    <form className="card stack" onSubmit={submit}>
      <div className="row" style={{ justifyContent: 'space-between' }}>
        <h2 className="section" style={{ margin: 0 }}>{t('Inteligência artificial (OpenAI)', 'Artificial intelligence (OpenAI)', 'Inteligencia artificial (OpenAI)')}</h2>
        <label className="row" style={{ gap: 8, fontSize: 13, color: 'var(--muted)' }}>
          <Switch checked={enabled} onChange={toggle} disabled={busy} label={t('Usar a IA', 'Use the AI', 'Usar la IA')} />{t('Usar a IA', 'Use the AI', 'Usar la IA')}
        </label>
      </div>
      <p className="dim" style={{ fontSize: 13 }}>
        {t('A IA confere o que o Automático bloqueia e analisa as gravações da página Sites. Vão para a OpenAI só os nomes dos domínios, nunca os aparelhos nem os IPs.', 'The AI checks what Automatic blocks and reviews the recordings from the Sites page. Only domain names go to OpenAI, never the devices or the IPs.', 'La IA revisa lo que bloquea Automático y analiza las grabaciones de la página Sitios. A OpenAI solo van los nombres de los dominios, nunca los dispositivos ni las IP.')}
      </p>
      <ErrorNote error={err ?? info.error} />
      <div className="field">
        <label htmlFor="ai-key">{t('Chave da API', 'API key', 'Clave de la API')}</label>
        <PasswordInput id="ai-key" autoComplete="off" required={false} value={key} onChange={setKey}
          placeholder={d?.key_set ? t(`Salva (${d.key_hint}). Cole outra para trocar`, `Saved (${d.key_hint}). Paste another to replace it`, `Guardada (${d.key_hint}). Pega otra para cambiarla`) : 'sk-...'} />
        <span className="hint">
          {t('Crie em platform.openai.com, em API keys.', 'Create it at platform.openai.com, under API keys.', 'Créala en platform.openai.com, en API keys.')}{' '}
          {d?.key_set && <button type="button" className="link-btn" onClick={removeKey}>{t('Apagar a chave salva', 'Delete the saved key', 'Borrar la clave guardada')}</button>}
        </span>
      </div>
      <div className="field">
        <label htmlFor="ai-model">{t('Modelo', 'Model', 'Modelo')}</label>
        <input id="ai-model" className="input" list="ai-models" value={model} onChange={(e) => setModel(e.target.value)} required />
        <datalist id="ai-models">{models.map((m) => <option key={m} value={m} />)}</datalist>
        <span className="hint">{modelsNote ?? (models.length
          ? t(`${models.length} modelos disponíveis na sua conta. O gpt-6-luna é o mais barato para isso.`, `${models.length} models available on your account. gpt-6-luna is the cheapest for this.`, `${models.length} modelos disponibles en tu cuenta. gpt-6-luna es el más barato para esto.`)
          : t('O gpt-6-luna é o mais barato para isso. Salve a chave para ver os modelos da sua conta.', 'gpt-6-luna is the cheapest for this. Save the key to see the models on your account.', 'gpt-6-luna es el más barato para esto. Guarda la clave para ver los modelos de tu cuenta.'))}</span>
      </div>
      {d && d.key_set && (
        <p className="dim" style={{ fontSize: 13 }}>
          {t(`${d.verdicts} domínios analisados`, `${d.verdicts} domains reviewed`, `${d.verdicts} dominios analizados`)}{d.pending ? t(`, ${d.pending} na fila`, `, ${d.pending} in the queue`, `, ${d.pending} en la cola`) : ''}.{' '}
          {d.verdicts > 0 && <button type="button" className="link-btn" onClick={clearVerdicts}>{t('Apagar análises', 'Delete reviews', 'Borrar análisis')}</button>}
          {d.last_error && <span className="error-text" style={{ display: 'block', marginTop: 4 }}>{t('Último erro:', 'Last error:', 'Último error:')} {d.last_error}</span>}
        </p>
      )}
      {d && <Spending info={d} rate={d.usd_brl} />}
    </form>
  )
}

/** Tokens and cost: last 24 h, last 30 days and since the start. */
function Spending({ info, rate: quote }: { info: AiInfo; rate: number | null }) {
  const u = info.usage
  // reais only in Portuguese; in English and Spanish the value stays in dollars
  const rate = getLang() === 'pt' ? quote : null
  const value = (p: AiSpent) => (rate ? money('BRL', p.usd * rate) : money('USD', p.usd))
  const rows: [string, AiSpent][] = [
    [t('Últimas 24 h', 'Last 24 h', 'Últimas 24 h'), u.day],
    [t('Últimos 30 dias', 'Last 30 days', 'Últimos 30 días'), u.month],
    [t('Desde o início', 'Since the start', 'Desde el inicio'), u.total],
  ]
  return (
    <div className="field">
      <label>{t('Gasto com a IA', 'AI spending', 'Gasto en IA')}</label>
      <div className="table-wrap">
        <table>
          <thead>
            <tr><th>{t('Período', 'Period', 'Período')}</th><th className="num" style={{ textAlign: 'right' }}>{t('Análises', 'Reviews', 'Análisis')}</th><th className="num" style={{ textAlign: 'right' }}>{t('Tokens de entrada', 'Input tokens', 'Tokens de entrada')}</th><th className="num" style={{ textAlign: 'right' }}>{t('Tokens de saída', 'Output tokens', 'Tokens de salida')}</th><th className="num" style={{ textAlign: 'right' }}>{t('Valor', 'Cost', 'Costo')}</th></tr>
          </thead>
          <tbody>
            {rows.map(([label, p]) => (
              <tr key={label}>
                <td>{label}</td>
                <td className="num" style={{ textAlign: 'right' }}>{fmtNum(p.requests)}</td>
                <td className="num" style={{ textAlign: 'right' }}>{fmtNum(p.input_tokens)}</td>
                <td className="num" style={{ textAlign: 'right' }}>{fmtNum(p.output_tokens)}</td>
                <td className="num" style={{ textAlign: 'right' }}>{value(p)}</td>
              </tr>
            ))}
          </tbody>
        </table>
      </div>
      <span className="hint">
        {t('Calculado pelo preço de tabela da OpenAI, que cobra em dólar.', "Based on OpenAI's list prices, charged in dollars.", 'Calculado con el precio de lista de OpenAI, que cobra en dólares.')}{' '}
        {getLang() === 'pt' && (rate && info.usd_brl_at
          ? `Dólar a ${money('BRL', rate)}, cotação de ${fmtDateTime(info.usd_brl_at)}, atualizada sozinha.`
          : 'Valor em dólar até o Hush conseguir buscar a cotação do dia (precisa da chave salva).')}
        {u.unpriced.length > 0 && ' ' + t(
          `Sem preço conhecido, fora do valor: ${u.unpriced.join(', ')}.`,
          `No known price, left out of the cost: ${u.unpriced.join(', ')}.`,
          `Sin precio conocido, fuera del costo: ${u.unpriced.join(', ')}.`,
        )}
      </span>
    </div>
  )
}

/** Configurações > Backup: download the whole setup as a file, or restore one. */
function BackupCard() {
  const [busy, setBusy] = useState(false)
  const [err, setErr] = useState<string | null>(null)

  const download = async () => {
    setErr(null)
    try {
      const data = await api('/backup')
      const blob = new Blob([JSON.stringify(data, null, 2)], { type: 'application/json' })
      const a = document.createElement('a')
      a.href = URL.createObjectURL(blob)
      const d = new Date()
      a.download = `${t('hush-configuracao', 'hush-settings', 'hush-configuracion')}-${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, '0')}-${String(d.getDate()).padStart(2, '0')}.json`
      a.click()
      URL.revokeObjectURL(a.href)
    } catch (e) {
      setErr((e as Error).message)
    }
  }

  const restore = async (file: File | undefined) => {
    if (!file) return
    setErr(null)
    let data: unknown
    try {
      data = JSON.parse(await file.text())
    } catch {
      return setErr(t('Esse arquivo não é uma configuração do Hush', 'This file is not a Hush configuration', 'Este archivo no es una configuración de Hush'))
    }
    if (!confirm(t('Restaurar essa configuração? As regras, listas, DNS de saída, categorias, horários e perfis de agora serão trocados pelos do arquivo. A senha e a chave da OpenAI continuam as mesmas.', 'Restore this configuration? The current rules, lists, upstream DNS, categories, schedules and profiles will be replaced by the ones in the file. The password and the OpenAI key stay the same.', '¿Restaurar esta configuración? Las reglas, listas, DNS de salida, categorías, horarios y perfiles actuales se cambiarán por los del archivo. La contraseña y la clave de OpenAI siguen iguales.'))) return
    setBusy(true)
    try {
      await api('/backup', { method: 'POST', body: data })
      toast(t('Configuração restaurada', 'Configuration restored', 'Configuración restaurada'))
      setTimeout(() => window.location.reload(), 800)
    } catch (e) {
      setErr((e as Error).message)
      setBusy(false)
    }
  }

  return (
    <div className="card stack">
      <h2 className="section">{t('Backup', 'Backup', 'Copia de seguridad')}</h2>
      <p className="dim" style={{ margin: 0, fontSize: 13 }}>
        {t('Guarde toda a configuração num arquivo: regras, listas, DNS de saída, nomes dos aparelhos, categorias, horários, perfis e estes ajustes. Use para trocar de máquina ou voltar atrás. A senha e a chave da OpenAI não vão no arquivo.', 'Save the whole configuration in a file: rules, lists, upstream DNS, device names, categories, schedules, profiles and these settings. Use it to move to another machine or to go back. The password and the OpenAI key are not in the file.', 'Guarda toda la configuración en un archivo: reglas, listas, DNS de salida, nombres de los dispositivos, categorías, horarios, perfiles y estos ajustes. Úsalo para cambiar de máquina o volver atrás. La contraseña y la clave de OpenAI no van en el archivo.')}
      </p>
      <ErrorNote error={err} />
      <div className="row" style={{ gap: 8 }}>
        <button className="btn btn-solid" onClick={download}>{t('Baixar configuração', 'Download configuration', 'Descargar configuración')}</button>
        <label className={`btn${busy ? ' disabled' : ''}`}>
          {busy ? t('Restaurando...', 'Restoring...', 'Restaurando...') : t('Restaurar de um arquivo', 'Restore from a file', 'Restaurar desde un archivo')}
          <input type="file" accept="application/json,.json" hidden disabled={busy} onChange={(e) => { restore(e.target.files?.[0]); e.target.value = '' }} />
        </label>
      </div>
    </div>
  )
}
