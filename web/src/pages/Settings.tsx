import { useEffect, useState } from 'react'
import { api, type Settings } from '../api'
import { ErrorNote, PageHead, Seg, toast, useLoad } from '../components/ui'
import { Icons } from '../icons'

export function SettingsPage() {
  const { data, error } = useLoad(() => api<Settings>('/settings'))
  const [s, setS] = useState<Settings | null>(null)
  const [nets, setNets] = useState('')
  const [saveError, setSaveError] = useState<string | null>(null)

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
      toast('Configurações salvas')
    } catch (e) {
      setSaveError((e as Error).message)
    }
  }

  return (
    <>
      <PageHead title="Ajustes do" accent="servidor" lede="Ajustes do servidor. O padrão já serve para a maioria das casas.">
        <button className="btn btn-solid" onClick={save}>{Icons.check}Salvar</button>
      </PageHead>
      <ErrorNote error={saveError} />
      <div className="grid grid-2 appear" style={{ marginTop: saveError ? 14 : 0 }}>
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
        </div>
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
        <PasswordCard />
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
