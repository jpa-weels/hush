import { useCallback, useEffect, useState, type ReactNode } from 'react'
import { addRule, ApiError, type Reason } from '../api'
import { Icons } from '../icons'

// ---- toast ----
export function toast(message: string) {
  window.dispatchEvent(new CustomEvent('addns:toast', { detail: message }))
}

export function ToastHost() {
  const [msg, setMsg] = useState<string | null>(null)
  useEffect(() => {
    let t: number | undefined
    const on = (e: Event) => {
      setMsg((e as CustomEvent<string>).detail)
      clearTimeout(t)
      t = window.setTimeout(() => setMsg(null), 3200)
    }
    window.addEventListener('addns:toast', on)
    return () => window.removeEventListener('addns:toast', on)
  }, [])
  return msg ? <div className="toast" role="status">{msg}</div> : null
}

// ---- data loading ----
export function useLoad<T>(load: () => Promise<T>, deps: unknown[] = [], refreshMs?: number) {
  const [data, setData] = useState<T | null>(null)
  const [error, setError] = useState<string | null>(null)
  // eslint-disable-next-line react-hooks/exhaustive-deps
  const reload = useCallback(() => load().then((d) => { setData(d); setError(null) }).catch((e) => setError(e.message)), deps)
  useEffect(() => {
    reload()
    if (!refreshMs) return
    const t = window.setInterval(reload, refreshMs)
    return () => clearInterval(t)
  }, [reload, refreshMs])
  return { data, error, reload, setData }
}

// ---- page header ----
export function PageHead({ eyebrow, title, accent, lede, children }: { eyebrow?: ReactNode; title: string; accent?: string; lede?: string; children?: ReactNode }) {
  return (
    <header className="page-head">
      <div>
        {eyebrow && <div className="eyebrow appear">{eyebrow}</div>}
        <h1 className="title appear" style={{ '--d': '0.08s' } as React.CSSProperties}>
          {title} {accent && <em>{accent}</em>}
        </h1>
        {lede && <p className="lede appear" style={{ '--d': '0.16s' } as React.CSSProperties}>{lede}</p>}
      </div>
      {children && <div className="row appear" style={{ '--d': '0.2s' } as React.CSSProperties}>{children}</div>}
    </header>
  )
}

export function ErrorNote({ error }: { error: string | null }) {
  if (!error) return null
  return <div className="notice notice-error" role="alert">{Icons.warn}<span>{error}</span></div>
}

export function Empty({ title, children }: { title: string; children?: ReactNode }) {
  return <div className="empty"><strong>{title}</strong>{children}</div>
}

/** `tone="block"`: turned on means blocking, so it lights up orange instead of blue. */
export function Switch({ checked, onChange, label, tone }: { checked: boolean; onChange: (v: boolean) => void; label: string; tone?: 'block' }) {
  return <button type="button" role="switch" aria-checked={checked} aria-label={label} className={tone === 'block' ? 'switch switch-block' : 'switch'} onClick={() => onChange(!checked)} />
}

export function Seg<T extends string>({ value, options, onChange, label }: { value: T; options: [T, string][]; onChange: (v: T) => void; label: string }) {
  return (
    <div className="seg" role="group" aria-label={label}>
      {options.map(([v, l]) => (
        <button key={v} type="button" aria-pressed={v === value} onClick={() => onChange(v)}>{l}</button>
      ))}
    </div>
  )
}

// ---- reasons ----
export function reasonText(r: Reason, listNames: Record<number, string> = {}): string {
  switch (r.kind) {
    case 'manual_block': return 'Bloqueado por você'
    case 'manual_allow': return 'Liberado por você'
    case 'category': return `Categoria: ${r.service}`
    case 'safe_search': return 'Busca segura'
    case 'list': return `Lista: ${listNames[r.list] ?? `#${r.list}`}`
    case 'list_exception': return `Exceção da lista ${listNames[r.list] ?? `#${r.list}`}`
    case 'auto': return 'Automático'
    case 'auto_marked': return 'Suspeito (só marcado)'
    case 'cname': return `Disfarçado (CNAME para ${r.target})`
    case 'paused': return 'Bloqueio pausado'
    case 'ai_block': return 'Bloqueado pela IA'
    case 'ai_allow': return 'Liberado pela IA'
    default: return ''
  }
}

const CATEGORY: Record<string, string> = { ad: 'Anúncio', tracker: 'Rastreador', malware: 'Golpe ou malware', normal: 'Serviço normal', unsure: 'Incerto' }

/** Seal that marks a decision taken by the AI. `reason` shows on hover. */
export function AiSeal({ block, reason, category }: { block: boolean; reason?: string; category?: string }) {
  const tip = [category ? CATEGORY[category] ?? category : null, reason].filter(Boolean).join(': ')
  return (
    <span className={`tag tag-ai${block ? '' : ' tag-ai-ok'}`} title={tip || undefined}>
      {Icons.auto}IA · {block ? 'Bloqueado' : 'Liberado'}
    </span>
  )
}

export function ActionTag({ action, reason }: { action: 'allow' | 'block'; reason: Reason }) {
  if (reason.kind === 'ai_block' || reason.kind === 'ai_allow') return <AiSeal block={reason.kind === 'ai_block'} />
  if (action === 'block') {
    const auto = reason.kind === 'auto'
    return <span className={`tag ${auto ? 'tag-auto' : 'tag-blocked'}`}>{Icons.block}{auto ? 'Automático' : 'Bloqueado'}</span>
  }
  if (reason.kind === 'auto_marked') return <span className="tag tag-auto">Suspeito</span>
  if (reason.kind === 'paused') return <span className="tag tag-auto">{Icons.pause}Pausado</span>
  return <span className="tag tag-allowed">{Icons.check}Liberado</span>
}

/** Block / allow buttons for one domain. */
export function DomainActions({ domain, blocked, onDone }: { domain: string; blocked: boolean; onDone?: (kind: 'block' | 'allow') => void }) {
  const [busy, setBusy] = useState(false)
  // The button flips right after the rule is saved, without waiting for a reload.
  const [isBlocked, setIsBlocked] = useState(blocked)
  useEffect(() => setIsBlocked(blocked), [blocked])
  const run = async (kind: 'block' | 'allow') => {
    setBusy(true)
    try {
      try {
        await addRule(kind, domain)
      } catch (e) {
        // Already like that (409): the click still did what was asked.
        if (!(e instanceof ApiError && e.status === 409)) throw e
      }
      toast(kind === 'block' ? `${domain} bloqueado` : `${domain} liberado`)
      setIsBlocked(kind === 'block')
      onDone?.(kind)
    } catch (e) {
      toast((e as Error).message)
    } finally {
      setBusy(false)
    }
  }
  return isBlocked ? (
    <button className="btn btn-sm" disabled={busy} onClick={() => run('allow')}>{Icons.check}Liberar</button>
  ) : (
    <button className="btn btn-sm btn-block" disabled={busy} onClick={() => run('block')}>{Icons.block}Bloquear</button>
  )
}
