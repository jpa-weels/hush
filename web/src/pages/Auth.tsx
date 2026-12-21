import { useState, type FormEvent } from 'react'
import { api } from '../api'
import { Logo } from '../icons'

export function AuthScreen({ setup, onDone }: { setup: boolean; onDone: () => void }) {
  const [code, setCode] = useState('')
  const [username, setUsername] = useState(setup ? 'admin' : '')
  const [password, setPassword] = useState('')
  const [error, setError] = useState<string | null>(null)
  const [busy, setBusy] = useState(false)

  const submit = async (e: FormEvent) => {
    e.preventDefault()
    setBusy(true)
    setError(null)
    try {
      if (setup) await api('/auth/setup', { method: 'POST', body: { code, username, password } })
      await api('/auth/login', { method: 'POST', body: { username, password } })
      onDone()
    } catch (err) {
      setError((err as Error).message)
    } finally {
      setBusy(false)
    }
  }

  return (
    <main className="auth">
      <div className="auth-box">
        <div style={{ display: 'flex', justifyContent: 'center', marginBottom: 22 }} className="appear">
          <span className="logo" style={{ padding: 0, fontSize: 18 }}><Logo />addns</span>
        </div>
        <h1 className="title appear" style={{ '--d': '0.08s' } as React.CSSProperties}>
          {setup ? <>Seu DNS, <em>sem anúncios</em></> : <>Bem-vindo <em>de volta</em></>}
        </h1>
        <p className="lede appear" style={{ '--d': '0.16s' } as React.CSSProperties}>
          {setup ? 'Crie o acesso ao painel. O código de 6 dígitos aparece no terminal do servidor.' : 'Entre para ver o que está sendo bloqueado na sua rede.'}
        </p>
        <form onSubmit={submit} className="appear" style={{ '--d': '0.24s' } as React.CSSProperties}>
          {setup && (
            <div className="field">
              <label htmlFor="code">Código do terminal</label>
              <input id="code" className="input num" inputMode="numeric" autoComplete="one-time-code" value={code} onChange={(e) => setCode(e.target.value)} required />
            </div>
          )}
          <div className="field">
            <label htmlFor="user">Usuário</label>
            <input id="user" className="input" autoComplete="username" value={username} onChange={(e) => setUsername(e.target.value)} required />
          </div>
          <div className="field">
            <label htmlFor="pw">Senha</label>
            <input id="pw" className="input" type="password" autoComplete={setup ? 'new-password' : 'current-password'} value={password} onChange={(e) => setPassword(e.target.value)} required minLength={setup ? 8 : undefined} />
            {setup && <span className="hint">Pelo menos 8 caracteres.</span>}
          </div>
          {error && <p className="error-text" role="alert">{error}</p>}
          <button className="btn btn-solid" style={{ height: 42, marginTop: 6 }} disabled={busy}>{setup ? 'Criar acesso' : 'Entrar'}</button>
        </form>
      </div>
    </main>
  )
}
