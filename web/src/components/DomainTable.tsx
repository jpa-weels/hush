import { useState } from 'react'
import { addRule, type AiVerdict, type SiteDomain } from '../api'
import { AiSeal, Empty, toast } from './ui'
import { fmtNum } from '../format'
import { Icons } from '../icons'
import { t } from '../i18n'

const status = (): Record<SiteDomain['status'], [string, string]> => ({
  allowed: [t('Liberado', 'Allowed', 'Permitido'), 'tag-allowed'],
  blocked_list: [t('Bloqueado pela lista', 'Blocked by a list', 'Bloqueado por una lista'), 'tag-blocked'],
  blocked_manual: [t('Bloqueado por você', 'Blocked by you', 'Bloqueado por ti'), 'tag-blocked'],
  blocked_auto: [t('Bloqueado automático', 'Blocked automatically', 'Bloqueado automáticamente'), 'tag-auto'],
  marked_auto: [t('Suspeito', 'Suspicious', 'Sospechoso'), 'tag-auto'],
  blocked_ai: [t('Bloqueado pela IA', 'Blocked by the AI', 'Bloqueado por la IA'), 'tag-ai'],
  allowed_ai: [t('Liberado pela IA', 'Allowed by the AI', 'Permitido por la IA'), 'tag-ai'],
})

/** Domains used by a site, with block / allow actions. */
export function DomainTable({ rows, onChange, ai = {} }: { rows: SiteDomain[]; onChange?: () => void; ai?: Record<string, AiVerdict> }) {
  const [busy, setBusy] = useState<string | null>(null)
  const [over, setOver] = useState<Record<string, SiteDomain['status']>>({})
  const labels = status()
  if (rows.length === 0) return <Empty title={t('Nenhum domínio encontrado', 'No domain found', 'No se encontró ningún dominio')}>{t('Abra o site no aparelho e tente de novo.', 'Open the site on the device and try again.', 'Abre el sitio en el dispositivo e inténtalo de nuevo.')}</Empty>

  const run = async (kind: 'block' | 'allow', domain: string) => {
    setBusy(domain)
    try {
      await addRule(kind, domain)
      toast(kind === 'block' ? t(`${domain} bloqueado`, `${domain} blocked`, `${domain} bloqueado`) : t(`${domain} liberado`, `${domain} allowed`, `${domain} permitido`))
      const next: Record<string, SiteDomain['status']> = {}
      rows.forEach((r) => {
        if (r.domain === domain || r.domain.endsWith(`.${domain}`)) next[r.domain] = kind === 'block' ? 'blocked_manual' : 'allowed'
      })
      setOver((o) => ({ ...o, ...next }))
      onChange?.()
    } catch (e) {
      toast((e as Error).message)
    } finally {
      setBusy(null)
    }
  }

  return (
    <div className="table-wrap">
      <table>
        <thead><tr><th>{t('Domínio', 'Domain', 'Dominio')}</th><th>{t('Consultas', 'Queries', 'Consultas')}</th><th>{t('Situação', 'Status', 'Estado')}</th><th /></tr></thead>
        <tbody>
          {rows.map((r) => {
            const st = over[r.domain] ?? r.status
            const [label, cls] = labels[st]
            const blocked = st.startsWith('blocked')
            const root = r.registrable && r.registrable !== r.domain ? r.registrable : null
            return (
              <tr key={r.domain}>
                <td className="domain">
                  <div className="row" style={{ gap: 8 }}>
                    {r.domain}
                    {r.known_ad && <span className="tag tag-ad">{t('Anúncio conhecido', 'Known ad', 'Anuncio conocido')}</span>}
                  </div>
                  {ai[r.domain] && st.endsWith('_ai') && <div className="ai-reason">{ai[r.domain].reason}</div>}
                </td>
                <td className="dim num">{fmtNum(r.count)}</td>
                <td>{st.endsWith('_ai')
                  ? <AiSeal block={st === 'blocked_ai'} reason={ai[r.domain]?.reason} category={ai[r.domain]?.category} />
                  : <span className={`tag ${cls}`}>{label}</span>}</td>
                <td className="actions">
                  <div className="row" style={{ justifyContent: 'flex-end', gap: 6 }}>
                    {blocked ? (
                      <button className="btn btn-sm" disabled={busy === r.domain} onClick={() => run('allow', r.domain)}>{Icons.check}{t('Liberar', 'Allow', 'Permitir')}</button>
                    ) : (
                      <>
                        <button className="btn btn-sm btn-block" disabled={busy === r.domain} onClick={() => run('block', r.domain)}>{Icons.block}{t('Bloquear este', 'Block this one', 'Bloquear este')}</button>
                        {root && <button className="btn btn-sm" disabled={busy === r.domain} onClick={() => run('block', root)} title={t(`Bloqueia ${root} e tudo abaixo dele`, `Blocks ${root} and everything under it`, `Bloquea ${root} y todo lo que está debajo`)}>{t('Domínio inteiro', 'Whole domain', 'Dominio completo')}</button>}
                      </>
                    )}
                  </div>
                </td>
              </tr>
            )
          })}
        </tbody>
      </table>
    </div>
  )
}
