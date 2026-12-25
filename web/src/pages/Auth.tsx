import { useState, type FormEvent } from 'react'
import { api } from '../api'
import { Icons, Logo } from '../icons'
import { LangPicker } from '../components/ui'
import { t } from '../i18n'

/** Password field with an eye button to show what was typed. */
export function PasswordInput({ id, value, onChange, autoComplete, minLength, required = true, placeholder }: {
  id: string; value: string; onChange: (v: string) => void; autoComplete: string; minLength?: number; required?: boolean; placeholder?: string
}) {
  const [show, setShow] = useState(false)
  return (
    <div className="pw-wrap">
      <input id={id} className="input" type={show ? 'text' : 'password'} autoComplete={autoComplete} value={value}
        onChange={(e) => onChange(e.target.value)} required={required} minLength={minLength} placeholder={placeholder} />
      <button type="button" className="pw-eye" onClick={() => setShow((v) => !v)}
        aria-label={show ? t('Esconder senha', 'Hide password', 'Ocultar contraseña') : t('Mostrar senha', 'Show password', 'Mostrar contraseña')} aria-pressed={show} title={show ? t('Esconder senha', 'Hide password', 'Ocultar contraseña') : t('Mostrar senha', 'Show password', 'Mostrar contraseña')}>
        {show ? Icons.eyeOff : Icons.eye}
      </button>
    </div>
  )
}

export function AuthScreen({ setup, onDone }: { setup: boolean; onDone: () => void }) {
  const [code, setCode] = useState('')
  const [username, setUsername] = useState(setup ? 'admin' : '')
  const [password, setPassword] = useState('')
  const [confirm, setConfirm] = useState('')
  const [error, setError] = useState<string | null>(null)
  const [busy, setBusy] = useState(false)

  const submit = async (e: FormEvent) => {
    e.preventDefault()
    if (setup && password !== confirm) {
      setError(t('As duas senhas não são iguais. Digite de novo.', 'The two passwords are not the same. Type them again.', 'Las dos contraseñas no son iguales. Escríbelas de nuevo.'))
      return
    }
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
          <span className="logo auth-logo"><Logo />Hush</span>
        </div>
        {setup && <div style={{ display: 'flex', justifyContent: 'center', marginBottom: 18 }} className="appear"><LangPicker /></div>}
        <h1 className="title appear" style={{ '--d': '0.08s' } as React.CSSProperties}>
          {setup
            ? <>{t('Seu DNS, ', 'Your DNS, ', 'Tu DNS, ')}<em>{t('sem anúncios', 'without ads', 'sin anuncios')}</em></>
            : <>{t('Bem-vindo ', 'Welcome ', 'Bienvenido ')}<em>{t('de volta', 'back', 'de nuevo')}</em></>}
        </h1>
        <p className="lede appear" style={{ '--d': '0.16s' } as React.CSSProperties}>
          {setup
            ? t('Crie o acesso ao painel. O código de 8 dígitos aparece na janela do Hush ou no log do servidor.', 'Create the panel access. The 8-digit code shows in the Hush window or in the server log.', 'Crea el acceso al panel. El código de 8 dígitos aparece en la ventana de Hush o en el registro del servidor.')
            : t('Entre para ver o que está sendo bloqueado na sua rede.', 'Sign in to see what is being blocked on your network.', 'Entra para ver qué se está bloqueando en tu red.')}
        </p>
        <form onSubmit={submit} className="appear" style={{ '--d': '0.24s' } as React.CSSProperties}>
          {setup && (
            <div className="field">
              <label htmlFor="code">{t('Código de acesso', 'Access code', 'Código de acceso')}</label>
              <input id="code" className="input num" inputMode="numeric" autoComplete="one-time-code" value={code} onChange={(e) => setCode(e.target.value)} required />
            </div>
          )}
          <div className="field">
            <label htmlFor="user">{t('Usuário', 'Username', 'Usuario')}</label>
            <input id="user" className="input" autoComplete="username" value={username} onChange={(e) => setUsername(e.target.value)} required />
          </div>
          <div className="field">
            <label htmlFor="pw">{t('Senha', 'Password', 'Contraseña')}</label>
            <PasswordInput id="pw" autoComplete={setup ? 'new-password' : 'current-password'} value={password} onChange={setPassword} minLength={setup ? 8 : undefined} />
            {setup && <span className="hint">{t('Pelo menos 8 caracteres.', 'At least 8 characters.', 'Al menos 8 caracteres.')}</span>}
          </div>
          {setup && (
            <div className="field">
              <label htmlFor="pw2">{t('Confirmar senha', 'Confirm password', 'Confirmar contraseña')}</label>
              <PasswordInput id="pw2" autoComplete="new-password" value={confirm} onChange={setConfirm} minLength={8} />
            </div>
          )}
          {error && <p className="error-text" role="alert">{error}</p>}
          <button className="btn btn-solid" style={{ height: 42, marginTop: 6 }} disabled={busy}>{setup ? t('Criar acesso', 'Create access', 'Crear acceso') : t('Entrar', 'Sign in', 'Entrar')}</button>
        </form>
      </div>
    </main>
  )
}
