import { locale, t } from './i18n'

export const fmtNum = (n: number) => n.toLocaleString(locale())

export function fmtTime(ts: number) {
  return new Date(ts).toLocaleTimeString(locale(), { hour: '2-digit', minute: '2-digit', second: '2-digit' })
}
export function fmtDateTime(ts: number) {
  return new Date(ts).toLocaleString(locale(), { day: '2-digit', month: '2-digit', hour: '2-digit', minute: '2-digit' })
}
export function fmtAgo(ts: number | null) {
  if (!ts) return t('nunca', 'never', 'nunca')
  const s = Math.round((Date.now() - ts) / 1000)
  if (s < 60) return t('agora', 'now', 'ahora')
  if (s < 3600) { const n = Math.round(s / 60); return t(`há ${n} min`, `${n} min ago`, `hace ${n} min`) }
  if (s < 86400) { const n = Math.round(s / 3600); return t(`há ${n} h`, `${n} h ago`, `hace ${n} h`) }
  const n = Math.round(s / 86400)
  return t(`há ${n} dias`, `${n} days ago`, `hace ${n} días`)
}

const QTYPES: Record<number, string> = { 1: 'A', 2: 'NS', 5: 'CNAME', 6: 'SOA', 12: 'PTR', 15: 'MX', 16: 'TXT', 28: 'AAAA', 33: 'SRV', 64: 'SVCB', 65: 'HTTPS' }
export const qtypeName = (n: number) => QTYPES[n] ?? String(n)
