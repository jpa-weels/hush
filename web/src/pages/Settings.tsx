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
  if (!s) return <><PageHead title="Configurações" /><ErrorNote error={error} /></>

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
    toast('Configurações salvas')
  }

  const clearHistory = async () => {
    if (!confirm('Apagar todo o histórico? Some tudo do Realtime, da Dashboard, do Automático e do Uso por aparelho. Não dá para desfazer.')) return
    try {
      await api('/history', { method: 'DELETE' })
      toast('Histórico apagado')
    } catch (e) {
      setSaveError((e as Error).message)
    }
  }

  return (
    <>
      <PageHead title="Ajustes do" accent="servidor" lede="Ajustes do servidor. O padrão já serve para a maioria das casas.">
        <Seg label={t('Aba', 'Tab', 'Pestaña')} value={tab} onChange={setTab} options={tabs()} />
        <button className="btn btn-solid" onClick={save}>{Icons.check}Salvar</button>
      </PageHead>
      <ErrorNote error={saveError} />
      {/* every tab stays mounted, so what was typed in one survives a visit to another */}
      <div className="appear" hidden={tab !== 'general'} style={{ ...ONE, marginTop: saveError ? 14 : 0 }}>
        <LanguageCard />
      </div>
      <div className="grid grid-2 appear" hidden={tab !== 'security'} style={{ marginTop: saveError ? 14 : 0 }}>
        <PasswordCard />
        <div className="card stack">
          <h2 className="section">Bloqueio</h2>
          <div className="field">
            <label>Resposta para domínio bloqueado</label>
            <Seg label="Resposta" value={s.blocking_mode} onChange={(blocking_mode) => setS({ ...s, blocking_mode })} options={[['null_ip', 'Endereço vazio (0.0.0.0)'], ['nxdomain', 'Domínio não existe']]} />
            <span className="hint">Endereço vazio é mais rápido e os apps não ficam tentando de novo.</span>
          </div>
          <div className="field">
            <label htmlFor="iv">Atualizar listas a cada (horas)</label>
            <input id="iv" className="input num" type="number" min={1} value={s.list_interval_h} onChange={(e) => setS({ ...s, list_interval_h: num(e.target.value) })} />
          </div>
          <div className="field">
            <label htmlFor="tz">Fuso horário dos horários de Categorias</label>
            <select id="tz" className="select" value={s.tz_offset_min} onChange={(e) => setS({ ...s, tz_offset_min: Number(e.target.value) })}>
              {TIMEZONES.map(([v, l]) => <option key={v} value={v}>{l}</option>)}
            </select>
            <span className="hint">O bloqueio e a liberação por horário seguem este relógio.</span>
          </div>
        </div>
        <div className="card stack">
          <h2 className="section">Segurança</h2>
          <div className="field">
            <label htmlFor="nets">Faixas de IP que podem usar o DNS</label>
            <textarea id="nets" className="input" style={{ height: 150, padding: 10, fontFamily: 'ui-monospace, monospace', fontSize: 12.5 }} value={nets} onChange={(e) => setNets(e.target.value)} />
            <span className="hint">Uma por linha. O padrão cobre só a rede da casa, para ninguém de fora usar seu servidor.</span>
          </div>
          <div className="field">
            <label htmlFor="rl">Limite por aparelho (consultas a cada 10 segundos)</label>
            <input id="rl" className="input num" type="number" min={1} value={s.rate_limit} onChange={(e) => setS({ ...s, rate_limit: num(e.target.value) })} />
          </div>
        </div>
      </div>
      <div className="appear" hidden={tab !== 'history'} style={ONE}>
        <div className="card stack">
          <h2 className="section">Histórico</h2>
          <div className="field">
            <label htmlFor="rd">Guardar consultas por (dias)</label>
            <input id="rd" className="input num" type="number" min={1} value={s.retention_days} onChange={(e) => setS({ ...s, retention_days: num(e.target.value) })} />
          </div>
          <div className="field">
            <label>Janela da página Sites (segundos antes e depois)</label>
            <div className="row">
              <input className="input num" style={{ width: 90 }} type="number" min={0} aria-label="Segundos antes" value={s.sites_window[0]} onChange={(e) => setS({ ...s, sites_window: [num(e.target.value), s.sites_window[1]] })} />
              <input className="input num" style={{ width: 90 }} type="number" min={1} aria-label="Segundos depois" value={s.sites_window[1]} onChange={(e) => setS({ ...s, sites_window: [s.sites_window[0], num(e.target.value)] })} />
            </div>
            <span className="hint">Tudo o que o aparelho pediu nesse intervalo conta como parte do site.</span>
          </div>
          <div className="field">
            <div>
              <button type="button" className="btn btn-block" onClick={clearHistory}>{Icons.trash}Limpar histórico</button>
            </div>
            <span className="hint">Apaga as consultas guardadas e os números da Dashboard. Regras, listas e aparelhos continuam.</span>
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
    if (next.length < 8) return setErr('A nova senha precisa ter pelo menos 8 caracteres')
    if (next !== again) return setErr('As duas senhas novas não são iguais')
    setBusy(true)
    try {
      await api('/auth/password', { method: 'POST', body: { current, new: next } })
      setErr(null)
      setCurrent(''); setNext(''); setAgain('')
      toast('Senha trocada. Outros aparelhos vão precisar entrar de novo')
    } catch (e) {
      setErr((e as Error).message)
    } finally {
      setBusy(false)
    }
  }

  return (
    <form className="card stack" onSubmit={submit}>
      <h2 className="section">Senha do painel</h2>
      <ErrorNote error={err} />
      <div className="field">
        <label htmlFor="pw-cur">Senha atual</label>
        <input id="pw-cur" className="input" type="password" autoComplete="current-password" value={current} onChange={(e) => setCurrent(e.target.value)} required />
      </div>
      <div className="field">
        <label htmlFor="pw-new">Nova senha</label>
        <input id="pw-new" className="input" type="password" autoComplete="new-password" minLength={8} value={next} onChange={(e) => setNext(e.target.value)} required />
      </div>
      <div className="field">
        <label htmlFor="pw-again">Repita a nova senha</label>
        <input id="pw-again" className="input" type="password" autoComplete="new-password" minLength={8} value={again} onChange={(e) => setAgain(e.target.value)} required />
        <span className="hint">Pelo menos 8 caracteres. Os outros aparelhos saem do painel e entram com a senha nova.</span>
      </div>
      <div><button className="btn btn-solid" disabled={busy}>{Icons.check}Trocar senha</button></div>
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
      setModelsNote(r.models.length ? null : 'A conta não devolveu nenhum modelo de texto.')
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
    if (await save()) toast('Configurações salvas')
  }

  /** The switch saves right away; only the on/off changes, the rest waits for Salvar. */
  const toggle = async (on: boolean) => {
    setEnabled(on)
    setBusy(true)
    try {
      await api('/ai', { method: 'PUT', body: { enabled: on, model: info.data?.model || model } })
      setErr(null)
      toast(on ? 'IA ligada' : 'IA desligada')
      info.reload()
    } catch (e) {
      setEnabled(!on)
      setErr((e as Error).message)
    } finally {
      setBusy(false)
    }
  }
  const removeKey = async () => {
    if (!confirm('Apagar a chave da OpenAI? A IA para de analisar.')) return
    await api('/ai', { method: 'PUT', body: { enabled: false, model, api_key: '' } }).catch((e) => setErr(e.message))
    setModels([])
    info.reload()
  }
  const clearVerdicts = async () => {
    if (!confirm('Apagar todas as análises da IA? Os domínios voltam a ser analisados quando aparecerem de novo.')) return
    await api('/ai/verdicts', { method: 'DELETE' }).catch((e) => setErr(e.message))
    toast('Análises da IA apagadas')
    info.reload()
  }

  const d = info.data
  return (
    <form className="card stack" onSubmit={submit}>
      <div className="row" style={{ justifyContent: 'space-between' }}>
        <h2 className="section" style={{ margin: 0 }}>Inteligência artificial (OpenAI)</h2>
        <label className="row" style={{ gap: 8, fontSize: 13, color: 'var(--muted)' }}>
          <Switch checked={enabled} onChange={toggle} disabled={busy} label="Usar a IA" />Usar a IA
        </label>
      </div>
      <p className="dim" style={{ fontSize: 13 }}>
        A IA confere o que o Automático bloqueia e analisa as gravações da página Sites. Vão para a OpenAI só os nomes dos domínios, nunca os aparelhos nem os IPs.
      </p>
      <ErrorNote error={err ?? info.error} />
      <div className="field">
        <label htmlFor="ai-key">Chave da API</label>
        <PasswordInput id="ai-key" autoComplete="off" required={false} value={key} onChange={setKey}
          placeholder={d?.key_set ? `Salva (${d.key_hint}). Cole outra para trocar` : 'sk-...'} />
        <span className="hint">
          Crie em platform.openai.com, em API keys.{' '}
          {d?.key_set && <button type="button" className="link-btn" onClick={removeKey}>Apagar a chave salva</button>}
        </span>
      </div>
      <div className="field">
        <label htmlFor="ai-model">Modelo</label>
        <input id="ai-model" className="input" list="ai-models" value={model} onChange={(e) => setModel(e.target.value)} required />
        <datalist id="ai-models">{models.map((m) => <option key={m} value={m} />)}</datalist>
        <span className="hint">{modelsNote ?? (models.length ? `${models.length} modelos disponíveis na sua conta. O gpt-6-luna é o mais barato para isso.` : 'O gpt-6-luna é o mais barato para isso. Salve a chave para ver os modelos da sua conta.')}</span>
      </div>
      {d && d.key_set && (
        <p className="dim" style={{ fontSize: 13 }}>
          {d.verdicts} domínios analisados{d.pending ? `, ${d.pending} na fila` : ''}.{' '}
          {d.verdicts > 0 && <button type="button" className="link-btn" onClick={clearVerdicts}>Apagar análises</button>}
          {d.last_error && <span className="error-text" style={{ display: 'block', marginTop: 4 }}>Último erro: {d.last_error}</span>}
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
      a.download = `hush-configuracao-${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, '0')}-${String(d.getDate()).padStart(2, '0')}.json`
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
      return setErr('Esse arquivo não é uma configuração do Hush')
    }
    if (!confirm('Restaurar essa configuração? As regras, listas, DNS de saída, categorias, horários e perfis de agora serão trocados pelos do arquivo. A senha e a chave da OpenAI continuam as mesmas.')) return
    setBusy(true)
    try {
      await api('/backup', { method: 'POST', body: data })
      toast('Configuração restaurada')
      setTimeout(() => window.location.reload(), 800)
    } catch (e) {
      setErr((e as Error).message)
      setBusy(false)
    }
  }

  return (
    <div className="card stack">
      <h2 className="section">Backup</h2>
      <p className="dim" style={{ margin: 0, fontSize: 13 }}>
        Guarde toda a configuração num arquivo: regras, listas, DNS de saída, nomes dos aparelhos, categorias, horários, perfis e estes ajustes. Use para trocar de máquina ou voltar atrás. A senha e a chave da OpenAI não vão no arquivo.
      </p>
      <ErrorNote error={err} />
      <div className="row" style={{ gap: 8 }}>
        <button className="btn btn-solid" onClick={download}>Baixar configuração</button>
        <label className={`btn${busy ? ' disabled' : ''}`}>
          {busy ? 'Restaurando...' : 'Restaurar de um arquivo'}
          <input type="file" accept="application/json,.json" hidden disabled={busy} onChange={(e) => { restore(e.target.files?.[0]); e.target.value = '' }} />
        </label>
      </div>
    </div>
  )
}
