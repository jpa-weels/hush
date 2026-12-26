// Thin fetch wrapper around the addns API (same host, session cookie).
import { t, type Lang } from './i18n'

export class ApiError extends Error {
  status: number
  constructor(status: number, message: string) {
    super(message)
    this.status = status
  }
}

export async function api<T = unknown>(path: string, opts: { method?: string; body?: unknown } = {}): Promise<T> {
  const res = await fetch(`/api${path}`, {
    method: opts.method ?? 'GET',
    credentials: 'same-origin',
    headers: opts.body !== undefined ? { 'Content-Type': 'application/json' } : undefined,
    body: opts.body !== undefined ? JSON.stringify(opts.body) : undefined,
  })
  if (res.status === 401 && !path.startsWith('/auth/')) {
    window.dispatchEvent(new Event('addns:logout'))
  }
  const text = await res.text()
  const data = text ? JSON.parse(text) : null
  if (!res.ok) throw new ApiError(res.status, data?.error ?? t('Algo deu errado. Tente de novo.', 'Something went wrong. Try again.', 'Algo salió mal. Inténtalo de nuevo.'))
  return data as T
}

export type Reason =
  | { kind: 'none' }
  | { kind: 'manual_allow' }
  | { kind: 'manual_block' }
  | { kind: 'category'; service: string }
  | { kind: 'safe_search'; target: string }
  | { kind: 'list_exception'; list: number }
  | { kind: 'list'; list: number }
  | { kind: 'auto'; score: number }
  | { kind: 'auto_marked'; score: number }
  | { kind: 'cname'; target: string }
  | { kind: 'paused' }
  | { kind: 'ai_block' }
  | { kind: 'ai_allow' }

export interface Summary {
  total_today: number
  blocked_today: number
  blocked_pct: number
  auto_blocked_today: number
  upstream_avg_ms: number
  cache_hit_pct: number
  rules_active: number
  log_dropped: number
  servfail: number
}
export interface Point { ts: number; total: number; blocked: number }
export interface TopRow { key: string; name: string | null; count: number }
export interface LogRow {
  ts_ms: number
  client: string
  client_name: string | null
  domain: string
  qtype: number
  action: 'allow' | 'block'
  reason: Reason
  upstream: string | null
  elapsed_us: number
  cached: boolean
}
export interface LiveEvent extends Omit<LogRow, 'client_name'> {}
export interface ListRow { id: number; name: string; url: string; enabled: boolean; rule_count: number; last_updated: number | null; last_error: string | null; in_use: number | null }
export interface Rule { id: number; kind: 'block' | 'allow'; domain: string; created: number }
export type UpstreamKind = 'udp' | 'doh' | 'dot'
export interface Upstream { name: string; kind: UpstreamKind; addr: string }
/** `ip` is "mac:<mac>" for a device that is away and whose IP went to another one. */
export interface Client { ip: string; name: string | null; last_seen_ms: number | null; mac: string | null }
export interface Settings {
  blocking_mode: 'null_ip' | 'nxdomain'
  allowed_nets: string[]
  rate_limit: number
  auto: { mode: 'off' | 'mark_only' | 'block'; threshold: number }
  sites_window: [number, number]
  list_interval_h: number
  retention_days: number
  /** Minutes from UTC for the Categorias schedules (Brasília = -180). */
  tz_offset_min: number
}
export interface SiteHit { site: string; client: string; client_name: string | null; first_ts: number; visits: number }
export type DomainStatus = 'allowed' | 'blocked_list' | 'blocked_manual' | 'blocked_auto' | 'marked_auto' | 'blocked_ai' | 'allowed_ai'
export interface SiteDomain { domain: string; registrable: string | null; count: number; status: DomainStatus; known_ad: boolean }
export type AiCategory = 'ad' | 'tracker' | 'malware' | 'normal' | 'unsure'
export interface AiVerdict { domain: string; block: boolean; category: AiCategory; reason: string; source: 'auto' | 'recording'; model: string; ts_ms: number }
/** 1 = Monday ... 7 = Sunday. A window that crosses midnight belongs to the day it starts. */
/** `devices`: IPs the rule applies to; empty = every device. `to` may be "24:00" (whole day). */
export interface Schedule { days: number[]; from: string; to: string; action: 'allow' | 'block'; devices: string[] }
/** A named set of devices ("Crianças"); schedules name it as "group:<id>". */
export interface Group { id: string; name: string; devices: string[] }
export interface UsageRow { card: string; card_name: string; service: string; name: string; queries: number; blocked: number; minutes: number; last_ts: number }
export interface CategoryService {
  id: string; name: string; domains: string[]; list: boolean
  /** Safe search: the hosts are answered as an alias of this name. */
  rewrite: string | null
  /** The switch: the normal state. */
  enabled: boolean
  /** The switch with the schedules applied, right now. */
  blocked_now: boolean
  next_change: { weekday: number; time: string } | null
  schedules: Schedule[]
}
export interface CategoryCard { id: string; name: string; about: string; services: CategoryService[]; schedules: Schedule[] }
export interface AutoRow {
  domain: string
  kind: 'auto' | 'auto_marked' | 'ai_block' | 'ai_allow'
  score: number
  count: number
  last_ts: number
  ai: Omit<AiVerdict, 'domain'> | null
  /** The Automático still catches it today (old rows may come from an older version). */
  caught_now: boolean
  /** What happens to it today, in the same order as the DNS. */
  now: AutoNow
}
export type AutoNow = 'manual_block' | 'category' | 'manual_allow' | 'list' | 'list_exception' | 'ai_block' | 'ai_allow' | 'auto' | 'auto_marked' | 'none'
export interface AiSpent { requests: number; input_tokens: number; cached_tokens: number; output_tokens: number; usd: number }
export interface AiInfo {
  enabled: boolean; model: string; key_set: boolean; key_hint: string | null; verdicts: number; pending: number; last_error: string | null
  /** R$ per US$ (commercial quote the server fetches) and when it was fetched. */
  usd_brl: number | null
  usd_brl_at: number | null
  usage: { day: AiSpent; month: AiSpent; total: AiSpent; unpriced: string[] }
}

export interface Pause { paused: boolean; until: number | null }
export const pauseBlocking = (minutes: number | null) => api<void>('/pause', { method: 'POST', body: minutes === null ? {} : { minutes } })
export const resumeBlocking = () => api<void>('/pause', { method: 'DELETE' })

export const addRule = (kind: 'block' | 'allow', domain: string) => api<Rule>('/rules', { method: 'POST', body: { kind, domain } })

export interface AuthStatus { setup_needed: boolean; logged_in: boolean; language: Lang | null }

/** Saves the install's language (Configurações > Geral, or the first access screen). */
export const saveLanguage = (language: Lang) => api('/language', { method: 'PUT', body: { language } })
