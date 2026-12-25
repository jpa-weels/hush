import { useCallback, useEffect, useState, type ReactNode } from 'react'
import { addRule, ApiError, saveLanguage, type Reason } from '../api'
import { Icons } from '../icons'
import { getLang, LANG_NAMES, LANGS, t, type Lang } from '../i18n'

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
export function Switch({ checked, onChange, label, tone, disabled }: { checked: boolean; onChange: (v: boolean) => void; label: string; tone?: 'block'; disabled?: boolean }) {
  return <button type="button" role="switch" aria-checked={checked} aria-label={label} disabled={disabled} className={tone === 'block' ? 'switch switch-block' : 'switch'} onClick={() => onChange(!checked)} />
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
    case 'manual_block': return t('Bloqueado por você', 'Blocked by you', 'Bloqueado por ti')
    case 'manual_allow': return t('Liberado por você', 'Allowed by you', 'Permitido por ti')
    case 'category': return t(`Categoria: ${r.service}`, `Category: ${r.service}`, `Categoría: ${r.service}`)
    case 'safe_search': return t('Busca segura', 'Safe search', 'Búsqueda segura')
    case 'list': { const n = listNames[r.list] ?? `#${r.list}`; return t(`Lista: ${n}`, `List: ${n}`, `Lista: ${n}`) }
    case 'list_exception': { const n = listNames[r.list] ?? `#${r.list}`; return t(`Exceção da lista ${n}`, `Exception in list ${n}`, `Excepción de la lista ${n}`) }
    case 'auto': return t('Automático', 'Automatic', 'Automático')
    case 'auto_marked': return t('Suspeito (só marcado)', 'Suspicious (only marked)', 'Sospechoso (solo marcado)')
    case 'cname': return t(`Disfarçado (CNAME para ${r.target})`, `Disguised (CNAME to ${r.target})`, `Disfrazado (CNAME a ${r.target})`)
    case 'paused': return t('Bloqueio pausado', 'Blocking paused', 'Bloqueo en pausa')
    case 'ai_block': return t('Bloqueado pela IA', 'Blocked by the AI', 'Bloqueado por la IA')
    case 'ai_allow': return t('Liberado pela IA', 'Allowed by the AI', 'Permitido por la IA')
    default: return ''
  }
}

const category = (c: string): string => ({
  ad: t('Anúncio', 'Ad', 'Anuncio'),
  tracker: t('Rastreador', 'Tracker', 'Rastreador'),
  malware: t('Golpe ou malware', 'Scam or malware', 'Estafa o malware'),
  normal: t('Serviço normal', 'Normal service', 'Servicio normal'),
  unsure: t('Incerto', 'Unsure', 'Incierto'),
} as Record<string, string>)[c] ?? c

/** Seal that marks a decision taken by the AI. `reason` shows on hover. */
export function AiSeal({ block, reason, category: cat }: { block: boolean; reason?: string; category?: string }) {
  const tip = [cat ? category(cat) : null, reason].filter(Boolean).join(': ')
  return (
    <span className={`tag tag-ai${block ? '' : ' tag-ai-ok'}`} title={tip || undefined}>
      {Icons.auto}{t('IA', 'AI', 'IA')} · {block ? t('Bloqueado', 'Blocked', 'Bloqueado') : t('Liberado', 'Allowed', 'Permitido')}
    </span>
  )
}

export function ActionTag({ action, reason }: { action: 'allow' | 'block'; reason: Reason }) {
  if (reason.kind === 'ai_block' || reason.kind === 'ai_allow') return <AiSeal block={reason.kind === 'ai_block'} />
  if (action === 'block') {
    const auto = reason.kind === 'auto'
    return <span className={`tag ${auto ? 'tag-auto' : 'tag-blocked'}`}>{Icons.block}{auto ? t('Automático', 'Automatic', 'Automático') : t('Bloqueado', 'Blocked', 'Bloqueado')}</span>
  }
  if (reason.kind === 'auto_marked') return <span className="tag tag-auto">{t('Suspeito', 'Suspicious', 'Sospechoso')}</span>
  if (reason.kind === 'paused') return <span className="tag tag-auto">{Icons.pause}{t('Pausado', 'Paused', 'En pausa')}</span>
  return <span className="tag tag-allowed">{Icons.check}{t('Liberado', 'Allowed', 'Permitido')}</span>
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
      toast(kind === 'block' ? t(`${domain} bloqueado`, `${domain} blocked`, `${domain} bloqueado`) : t(`${domain} liberado`, `${domain} allowed`, `${domain} permitido`))
      setIsBlocked(kind === 'block')
      onDone?.(kind)
    } catch (e) {
      toast((e as Error).message)
    } finally {
      setBusy(false)
    }
  }
  return isBlocked ? (
    <button className="btn btn-sm" disabled={busy} onClick={() => run('allow')}>{Icons.check}{t('Liberar', 'Allow', 'Permitir')}</button>
  ) : (
    <button className="btn btn-sm btn-block" disabled={busy} onClick={() => run('block')}>{Icons.block}{t('Bloquear', 'Block', 'Bloquear')}</button>
  )
}

// ---- pagination ----
export const PAGE_SIZES = [25, 50, 100, 200] as const

/** Page and page size of a list; the size is remembered per list in this browser. */
export function usePager<T>(rows: T[], key: string) {
  const [size, setSizeState] = useState<number>(() => {
    const v = Number(localStorage.getItem(`pager:${key}`))
    return (PAGE_SIZES as readonly number[]).includes(v) ? v : 25
  })
  const [page, setPage] = useState(1)
  const pages = Math.max(1, Math.ceil(rows.length / size))
  const current = Math.min(page, pages)
  const setSize = (n: number) => {
    localStorage.setItem(`pager:${key}`, String(n))
    setSizeState(n)
    setPage(1)
  }
  return { page: current, pages, size, setPage, setSize, total: rows.length, slice: rows.slice((current - 1) * size, current * size) }
}

/** Arrows, "1–25 de 340" and the page size. `more`: the server has older rows past the last page. */
export function Pager({ pager, more = false, onNext }: { pager: ReturnType<typeof usePager<unknown>>; more?: boolean; onNext?: () => void }) {
  const { page, pages, size, total, setPage, setSize } = pager
  if (total === 0) return null
  const from = (page - 1) * size + 1
  const to = Math.min(page * size, total)
  const canNext = page < pages || more
  return (
    <div className="pager">
      <label className="pager-size">
        <select className="select" value={size} onChange={(e) => setSize(Number(e.target.value))} aria-label={t('Itens por página', 'Items per page', 'Elementos por página')}>
          {PAGE_SIZES.map((n) => <option key={n} value={n}>{t(`${n} por página`, `${n} per page`, `${n} por página`)}</option>)}
        </select>
      </label>
      <span className="pager-count">{from}–{to} {t('de', 'of', 'de')} {total}{more ? '+' : ''}</span>
      <div className="row" style={{ gap: 4 }}>
        <button type="button" className="btn btn-sm btn-ghost" disabled={page <= 1} onClick={() => setPage(page - 1)} aria-label={t('Página anterior', 'Previous page', 'Página anterior')}>{Icons.left}</button>
        <span className="pager-page">{page} / {pages}{more ? '+' : ''}</span>
        <button type="button" className="btn btn-sm btn-ghost" disabled={!canNext} onClick={() => (page < pages ? setPage(page + 1) : onNext?.())} aria-label={t('Próxima página', 'Next page', 'Página siguiente')}>{Icons.right}</button>
      </div>
    </div>
  )
}
/** Português / English / Español. Saves the install's language and reloads the panel in it. */
/** Language switch. `short` shows PT / EN / ES, for the corner of the first access screen. */
export function LangPicker({ short = false }: { short?: boolean }) {
  const [busy, setBusy] = useState(false)
  const change = async (l: Lang) => {
    if (l === getLang() || busy) return
    setBusy(true)
    try {
      await saveLanguage(l)
      location.reload()
    } catch (e) {
      toast((e as Error).message)
      setBusy(false)
    }
  }
  return <Seg value={getLang()} options={LANGS.map((l) => [l, short ? l.toUpperCase() : LANG_NAMES[l]] as [Lang, string])} onChange={change} label={t('Idioma', 'Language', 'Idioma')} />
}
