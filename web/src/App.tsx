import { useEffect, useState, type ReactNode } from 'react'
import { api } from './api'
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

const PAGES: { path: string; label: string; icon: ReactNode; view: () => ReactNode }[] = [
  { path: '/', label: 'Dashboard', icon: Icons.dashboard, view: () => <Dashboard /> },
  { path: '/log', label: 'Log', icon: Icons.log, view: () => <LogPage /> },
  { path: '/sites', label: 'Sites', icon: Icons.sites, view: () => <SitesPage /> },
  { path: '/listas', label: 'Listas', icon: Icons.lists, view: () => <ListsPage /> },
  { path: '/regras', label: 'Regras', icon: Icons.rules, view: () => <RulesPage /> },
  { path: '/automatico', label: 'Automático', icon: Icons.auto, view: () => <AutoPage /> },
  { path: '/dns', label: 'DNS de saída', icon: Icons.upstream, view: () => <UpstreamsPage /> },
  { path: '/aparelhos', label: 'Aparelhos', icon: Icons.clients, view: () => <ClientsPage /> },
  { path: '/configuracoes', label: 'Configurações', icon: Icons.settings, view: () => <SettingsPage /> },
  { path: '/ajuda', label: 'Ajuda', icon: Icons.help, view: () => <HelpPage /> },
]

type Auth = { setup_needed: boolean; logged_in: boolean } | null

export default function App() {
  const [auth, setAuth] = useState<Auth>(null)
  const path = usePath()

  const check = () => api<Auth>('/auth/status').then(setAuth).catch(() => setAuth({ setup_needed: false, logged_in: false }))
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

  const page = PAGES.find((p) => p.path === path) ?? PAGES[0]
  const logout = async () => {
    await api('/auth/logout', { method: 'POST' }).catch(() => {})
    check()
  }

  return (
    <>
      <div className="grain" />
      <div className="topbar">
        <a className="logo" href="/" onClick={(e) => { e.preventDefault(); navigate('/') }} style={{ padding: 0 }}><Logo />addns</a>
        <button className="btn btn-ghost" aria-label="Abrir menu" onClick={() => document.body.classList.toggle('menu-open')}>{Icons.menu}</button>
      </div>
      <div className="backdrop" onClick={() => document.body.classList.remove('menu-open')} />
      <div className="shell">
        <aside className="side">
          <a className="logo" href="/" onClick={(e) => { e.preventDefault(); navigate('/') }}><Logo />addns <small>painel</small></a>
          <nav aria-label="Principal" style={{ display: 'flex', flexDirection: 'column', gap: 3 }}>
            {PAGES.map((p) => (
              <a key={p.path} href={p.path} className="nav-link" aria-current={p.path === page.path ? 'page' : undefined}
                onClick={(e) => { e.preventDefault(); navigate(p.path) }}>
                {p.icon}{p.label}
              </a>
            ))}
          </nav>
          <div className="side-foot">
            <span>Conectado</span>
            <button className="btn btn-ghost btn-sm" onClick={logout} aria-label="Sair">{Icons.logout}Sair</button>
          </div>
        </aside>
        <main className="main" key={page.path}>{page.view()}</main>
      </div>
      <ToastHost />
    </>
  )
}
