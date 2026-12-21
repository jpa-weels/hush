import { api, type AutoRow, type Settings } from '../api'
import { DomainActions, Empty, ErrorNote, PageHead, Seg, toast, useLoad } from '../components/ui'
import { fmtAgo, fmtNum } from '../format'

export function AutoPage() {
  const rows = useLoad(() => api<AutoRow[]>('/auto'))
  const settings = useLoad(() => api<Settings>('/settings'))
  const s = settings.data

  const save = async (next: Settings) => {
    try {
      await api('/settings', { method: 'PUT', body: next })
      settings.setData(next)
      toast('Detecção automática atualizada')
    } catch (e) {
      toast((e as Error).message)
    }
  }

  return (
    <>
      <PageHead title="Detecção" accent="automática" lede="Domínios que não estão em lista nenhuma, mas têm cara de anúncio ou rastreador pelo nome." />
      <ErrorNote error={rows.error ?? settings.error} />
      {s && (
        <div className="card stack appear" style={{ marginBottom: 16 }}>
          <div className="row">
            <div style={{ flex: '1 1 260px' }}>
              <h2 className="section" style={{ marginBottom: 4 }}>Modo</h2>
              <p className="dim" style={{ fontSize: 13 }}>Só marcar mostra no log sem bloquear. Bom para testar antes.</p>
            </div>
            <Seg label="Modo" value={s.auto.mode} onChange={(mode) => save({ ...s, auto: { ...s.auto, mode } })} options={[['block', 'Bloquear'], ['mark_only', 'Só marcar'], ['off', 'Desligado']]} />
          </div>
          <div className="row">
            <div style={{ flex: '1 1 260px' }}>
              <h2 className="section" style={{ marginBottom: 4 }}>Rigor</h2>
              <p className="dim" style={{ fontSize: 13 }}>No Normal, o nome precisa de dois sinais para bloquear. O Rigoroso bloqueia com um só e erra mais.</p>
            </div>
            <Seg label="Rigor" value={String(s.auto.threshold)} onChange={(t) => save({ ...s, auto: { ...s.auto, threshold: Number(t) } })} options={[['80', 'Leve'], ['60', 'Normal'], ['40', 'Rigoroso']]} />
          </div>
        </div>
      )}
      <div className="table-wrap appear" style={{ '--d': '0.1s' } as React.CSSProperties}>
        {rows.data && rows.data.length === 0 ? <Empty title="Nada detectado nos últimos 7 dias">Quando aparecer algo suspeito, ele entra aqui.</Empty> : (
          <table>
            <thead><tr><th>Domínio</th><th>Situação</th><th>Pontos</th><th>Consultas</th><th>Última vez</th><th /></tr></thead>
            <tbody>
              {rows.data?.map((r) => (
                <tr key={`${r.domain}-${r.kind}`}>
                  <td className="domain">{r.domain}</td>
                  <td><span className="tag tag-auto">{r.kind === 'auto' ? 'Bloqueado' : 'Só marcado'}</span></td>
                  <td className="num">{r.score}</td>
                  <td className="num dim">{fmtNum(r.count)}</td>
                  <td className="dim">{fmtAgo(r.last_ts)}</td>
                  <td className="actions"><DomainActions domain={r.domain} blocked={r.kind === 'auto'} onDone={rows.reload} /></td>
                </tr>
              ))}
            </tbody>
          </table>
        )}
      </div>
    </>
  )
}
