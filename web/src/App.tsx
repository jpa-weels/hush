import { useEffect, useState, type ReactNode } from 'react'
import { api, saveLanguage, type AuthStatus } from './api'
import { browserLang, setLang, t } from './i18n'
import { Icons, Logo } from './icons'
import { navigate, usePath } from './router'
import { ToastHost } from './components/ui'
import { AuthScreen } from './pages/Auth'
import { Dashboard } from './pages/Dashboard'
import { LogPage } from './pages/Log'
import { SitesPage } from './pages/Sites'
import { ListsPage } from './pages/Lists'
import { RulesPage } from './pages/Rules'
import { AutoPage } from './pages/Auto'
import { UpstreamsPage } from './pages/Upstreams'
import { ClientsPage } from './pages/Clients'
import { SettingsPage } from './pages/Settings'
import { HelpPage } from './pages/Help'

// A function, not a constant: the labels need the language, known only after /auth/status.
const pages = (): { path: string; label: string; icon: ReactNode; view: () => ReactNode }[] => [
  { path: '/', label: 'Dashboard', icon: Icons.dashboard, view: () => <Dashboard /> },
  { path: '/log', label: 'Realtime', icon: Icons.log, view: () => <LogPage /> },
  { path: '/listas', label: t('Listas', 'Lists', 'Listas'), icon: Icons.lists, view: () => <ListsPage /> },
  { path: '/dns', label: 'DNS', icon: Icons.upstream, view: () => <UpstreamsPage /> },
  { path: '/sites', label: t('Sites', 'Sites', 'Sitios'), icon: Icons.sites, view: () => <SitesPage /> },
  { path: '/regras', label: t('Regras', 'Rules', 'Reglas'), icon: Icons.rules, view: () => <RulesPage /> },
  { path: '/automatico', label: t('Automático', 'Automatic', 'Automático'), icon: Icons.auto, view: () => <AutoPage /> },
  { path: '/aparelhos', label: t('Aparelhos', 'Devices', 'Dispositivos'), icon: Icons.clients, view: () => <ClientsPage /> },
  { path: '/configuracoes', label: t('Configurações', 'Settings', 'Configuración'), icon: Icons.settings, view: () => <SettingsPage /> },
  { path: '/ajuda', label: t('Ajuda', 'Help', 'Ayuda'), icon: Icons.help, view: () => <HelpPage /> },
]

type Auth = AuthStatus | null

/** Reads the login state and the install's language. A new install takes the browser's language. */
async function loadStatus(): Promise<AuthStatus> {
  const s = await api<AuthStatus>('/auth/status')
  setLang(s.language ?? browserLang())
  if (!s.language && s.setup_needed) await saveLanguage(browserLang()).catch(() => {})
  return s
}

export default function App() {
  const [auth, setAuth] = useState<Auth>(null)
  const path = usePath()
  const [collapsed, setCollapsed] = useState(() => localStorage.getItem('side-collapsed') === '1')

  const check = () => loadStatus().then(setAuth).catch(() => setAuth({ setup_needed: false, logged_in: false, language: null }))
  useEffect(() => {
    check()
    const out = () => setAuth((a) => (a ? { ...a, logged_in: false } : a))
    window.addEventListener('addns:logout', out)
    return () => window.removeEventListener('addns:logout', out)
  }, [])
  useEffect(() => {
    document.body.classList.remove('menu-open')
    window.scrollTo(0, 0)
  }, [path])

  if (!auth) return <div className="grain" />
  if (!auth.logged_in) return <><div className="grain" /><AuthScreen setup={auth.setup_needed} onDone={check} /><ToastHost /></>

  const PAGES = pages()
  const page = PAGES.find((p) => p.path === path) ?? PAGES[0]
  const toggleSide = () => setCollapsed((c) => {
    localStorage.setItem('side-collapsed', c ? '0' : '1')
    return !c
  })
  const logout = async () => {
    await api('/auth/logout', { method: 'POST' }).catch(() => {})
    check()
  }

  return (
    <>
      <div className="grain" />
      <div className="topbar">
        <a className="logo" href="/" onClick={(e) => { e.preventDefault(); navigate('/') }} style={{ padding: 0 }}><Logo />Hush</a>
        <button className="btn btn-ghost" aria-label={t('Abrir menu', 'Open menu', 'Abrir menú')} onClick={() => document.body.classList.toggle('menu-open')}>{Icons.menu}</button>
      </div>
      <div className="backdrop" onClick={() => document.body.classList.remove('menu-open')} />
      <div className={collapsed ? 'shell collapsed' : 'shell'}>
        <aside className="side">
          <a className="logo side-logo" href="/" aria-label={t('Hush, início', 'Hush, home', 'Hush, inicio')} onClick={(e) => { e.preventDefault(); navigate('/') }}><Logo /><span className="label">Hush</span></a>
          <hr className="side-divider" />
          <nav aria-label={t('Principal', 'Main', 'Principal')} style={{ display: 'flex', flexDirection: 'column', gap: 3 }}>
            {PAGES.map((p) => (
              <a key={p.path} href={p.path} className="nav-link" aria-current={p.path === page.path ? 'page' : undefined}
                title={collapsed ? p.label : undefined}
                onClick={(e) => { e.preventDefault(); navigate(p.path) }}>
                {p.icon}<span className="label">{p.label}</span>
              </a>
            ))}
          </nav>
          <div className="side-foot">
            <span className="label">{t('Conectado', 'Signed in', 'Conectado')}</span>
            <button className="btn btn-ghost btn-sm" onClick={logout} aria-label={t('Sair', 'Sign out', 'Salir')} title={collapsed ? t('Sair', 'Sign out', 'Salir') : undefined}>{Icons.logout}<span className="label">{t('Sair', 'Sign out', 'Salir')}</span></button>
          </div>
          <button type="button" className="nav-link side-toggle" onClick={toggleSide} aria-expanded={!collapsed}
            aria-label={collapsed ? t('Expandir menu', 'Expand menu', 'Expandir menú') : t('Recolher menu', 'Collapse menu', 'Contraer menú')} title={collapsed ? t('Expandir menu', 'Expand menu', 'Expandir menú') : undefined}>
            {collapsed ? Icons.sideExpand : Icons.sideCollapse}<span className="label">{t('Recolher menu', 'Collapse menu', 'Contraer menú')}</span>
          </button>
        </aside>
        <main className="main" key={page.path}>{page.view()}</main>
      </div>
      <ToastHost />
    </>
  )
}
