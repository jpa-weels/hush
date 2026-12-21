import { useState } from 'react'
import { addRule, type SiteDomain } from '../api'
import { Empty, toast } from './ui'
import { fmtNum } from '../format'
import { Icons } from '../icons'

const STATUS: Record<SiteDomain['status'], [string, string]> = {
  allowed: ['Liberado', 'tag-allowed'],
  blocked_list: ['Bloqueado pela lista', 'tag-blocked'],
  blocked_manual: ['Bloqueado por você', 'tag-blocked'],
  blocked_auto: ['Bloqueado automático', 'tag-auto'],
  marked_auto: ['Suspeito', 'tag-auto'],
}

/** Domains used by a site, with block / allow actions. */
export function DomainTable({ rows, onChange }: { rows: SiteDomain[]; onChange?: () => void }) {
  const [busy, setBusy] = useState<string | null>(null)
  const [over, setOver] = useState<Record<string, SiteDomain['status']>>({})
  if (rows.length === 0) return <Empty title="Nenhum domínio encontrado">Abra o site no aparelho e tente de novo.</Empty>

  const run = async (kind: 'block' | 'allow', domain: string) => {
    setBusy(domain)
    try {
      await addRule(kind, domain)
      toast(kind === 'block' ? `${domain} bloqueado` : `${domain} liberado`)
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
        <thead><tr><th>Domínio</th><th>Consultas</th><th>Situação</th><th /></tr></thead>
        <tbody>
          {rows.map((r) => {
            const status = over[r.domain] ?? r.status
            const [label, cls] = STATUS[status]
            const blocked = status.startsWith('blocked')
            const root = r.registrable && r.registrable !== r.domain ? r.registrable : null
            return (
              <tr key={r.domain}>
                <td className="domain">
                  <div className="row" style={{ gap: 8 }}>
                    {r.domain}
                    {r.known_ad && <span className="tag tag-ad">Anúncio conhecido</span>}
                  </div>
                </td>
                <td className="dim num">{fmtNum(r.count)}</td>
                <td><span className={`tag ${cls}`}>{label}</span></td>
                <td className="actions">
                  <div className="row" style={{ justifyContent: 'flex-end', gap: 6 }}>
                    {blocked ? (
                      <button className="btn btn-sm" disabled={busy === r.domain} onClick={() => run('allow', r.domain)}>{Icons.check}Liberar</button>
                    ) : (
                      <>
                        <button className="btn btn-sm btn-block" disabled={busy === r.domain} onClick={() => run('block', r.domain)}>{Icons.block}Bloquear este</button>
                        {root && <button className="btn btn-sm" disabled={busy === r.domain} onClick={() => run('block', root)} title={`Bloqueia ${root} e tudo abaixo dele`}>Domínio inteiro</button>}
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
