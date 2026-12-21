import { useState } from 'react'
import { api, type AiInfo, type AutoRow, type Settings } from '../api'
import { AiSeal, DomainActions, Empty, ErrorNote, PageHead, Seg, toast, useLoad } from '../components/ui'
import { fmtAgo, fmtNum } from '../format'
import { navigate } from '../router'

function Situation({ r, aiOn }: { r: AutoRow; aiOn: boolean }) {
  if (r.ai) return <AiSeal block={r.ai.block} reason={r.ai.reason} category={r.ai.category} />
  if (!r.caught_now) return (
    <div className="stack" style={{ gap: 4, alignItems: 'flex-start' }}>
      <span className="tag">Não é mais pego</span>
      <span className="ai-queue">Liberado: a detecção mudou</span>
    </div>
  )
  return (
    <div className="stack" style={{ gap: 4, alignItems: 'flex-start' }}>
      <span className="tag tag-auto">{r.kind === 'auto' ? 'Bloqueado' : 'Só marcado'}</span>
      {aiOn && <span className="ai-queue">Esperando a IA</span>}
    </div>
  )
}

function AiStatus({ ai, waiting, onDone }: { ai: AiInfo; waiting: number; onDone: () => void }) {
  const on = ai.enabled && ai.key_set
  const [busy, setBusy] = useState(false)
  const analyze = async () => {
    setBusy(true)
    try {
      const r = await api<{ reviewed: number }>('/ai/review-auto', { method: 'POST' })
      toast(r.reviewed ? `A IA analisou ${r.reviewed} ${r.reviewed === 1 ? 'domínio' : 'domínios'}` : 'Nada novo para analisar')
      onDone()
    } catch (e) {
      toast((e as Error).message)
    } finally {
      setBusy(false)
    }
  }
  return (
    <div className="row">
      <div style={{ flex: '1 1 260px' }}>
        <h2 className="section" style={{ marginBottom: 4 }}>Revisão pela IA</h2>
        <p className="dim" style={{ fontSize: 13 }}>
          {on
            ? <>A OpenAI ({ai.model}) confere cada domínio que o Automático pega e decide se fica bloqueado. {fmtNum(ai.verdicts)} já analisados{ai.pending ? `, ${ai.pending} na fila` : ''}.</>
            : 'Desligada. Com ela ligada, a OpenAI confere o que o Automático pega e libera o que for serviço normal.'}
        </p>
        {on && ai.last_error && <p className="error-text" style={{ fontSize: 13, marginTop: 6 }}>Último erro: {ai.last_error}</p>}
      </div>
      <div className="row" style={{ gap: 8 }}>
        {on && waiting > 0 && <button className="btn btn-solid" disabled={busy} onClick={analyze}>{busy ? 'Analisando…' : `Analisar agora (${waiting})`}</button>}
        <button className="btn btn-ghost" onClick={() => navigate('/configuracoes')}>{on ? 'Ajustar' : 'Ligar em Configurações'}</button>
      </div>
    </div>
  )
}

export function AutoPage() {
  const rows = useLoad(() => api<AutoRow[]>('/auto'))
  const settings = useLoad(() => api<Settings>('/settings'))
  const ai = useLoad(() => api<AiInfo>('/ai'))
  const s = settings.data
  const aiOn = !!ai.data && ai.data.enabled && ai.data.key_set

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
      <ErrorNote error={rows.error ?? settings.error ?? ai.error} />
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
          {ai.data && <AiStatus ai={ai.data} waiting={rows.data?.filter((r) => r.caught_now && !r.ai).length ?? 0} onDone={() => { rows.reload(); ai.reload() }} />}
        </div>
      )}
      <div className="table-wrap appear" style={{ '--d': '0.1s' } as React.CSSProperties}>
        {rows.data && rows.data.length === 0 ? <Empty title="Nada detectado nos últimos 7 dias">Quando aparecer algo suspeito, ele entra aqui.</Empty> : (
          <table>
            <thead><tr><th>Domínio</th><th>Situação</th><th>Pontos</th><th>Consultas</th><th>Última vez</th><th /></tr></thead>
            <tbody>
              {rows.data?.map((r) => {
                const blocked = r.ai ? r.ai.block : r.caught_now && r.kind === 'auto'
                return (
                  <tr key={r.domain} style={!r.ai && !r.caught_now ? { opacity: 0.6 } : undefined}>
                    <td className="domain">
                      {r.domain}
                      {r.ai && <div className="ai-reason">{r.ai.reason}</div>}
                    </td>
                    <td><Situation r={r} aiOn={aiOn} /></td>
                    <td className="num">{r.score || '·'}</td>
                    <td className="num dim">{fmtNum(r.count)}</td>
                    <td className="dim">{fmtAgo(r.last_ts)}</td>
                    <td className="actions"><DomainActions domain={r.domain} blocked={blocked} onDone={rows.reload} /></td>
                  </tr>
                )
              })}
            </tbody>
          </table>
        )}
      </div>
    </>
  )
}
