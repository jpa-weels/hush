import { useState } from 'react'
import { api, type AiInfo, type AutoNow, type AutoRow, type Rule, type Settings } from '../api'
import { AiSeal, DomainActions, Empty, ErrorNote, PageHead, Pager, Seg, toast, useLoad, usePager } from '../components/ui'
import { fmtAgo, fmtNum } from '../format'
import { navigate } from '../router'
import { Icons } from '../icons'

const NOW: Record<AutoNow, [string, string, string?]> = {
  manual_block: ['Bloqueado por você', 'tag-blocked'],
  manual_allow: ['Liberado por você', 'tag-allowed'],
  category: ['Bloqueado pela categoria', 'tag-blocked'],
  list: ['Bloqueado pela lista', 'tag-blocked'],
  list_exception: ['Liberado pela lista', 'tag-allowed'],
  ai_block: ['', ''],
  ai_allow: ['', ''],
  auto: ['Bloqueado pelo Automático', 'tag-auto'],
  auto_marked: ['Suspeito (só marcado)', 'tag-auto'],
  none: ['Liberado', 'tag-allowed', 'Foi bloqueado antes por engano. Hoje passa normal.'],
}

const BLOCKED: AutoNow[] = ['manual_block', 'category', 'list', 'ai_block', 'auto']
type Show = 'all' | 'blocked' | 'allowed'

/** Deletes the rule you made for this domain (the closest one: a rule also covers subdomains). */
async function removeRule(r: AutoRow) {
  const kind = r.now === 'manual_block' ? 'block' : 'allow'
  const rules = await api<Rule[]>('/rules')
  const rule = rules
    .filter((x) => x.kind === kind && (r.domain === x.domain || r.domain.endsWith(`.${x.domain}`)))
    .sort((a, b) => b.domain.length - a.domain.length)[0]
  if (!rule) throw new Error('Essa regra já não existe')
  await api(`/rules/${rule.id}`, { method: 'DELETE' })
  return rule
}

function Situation({ r, aiOn }: { r: AutoRow; aiOn: boolean }) {
  if ((r.now === 'ai_block' || r.now === 'ai_allow') && r.ai) return <AiSeal block={r.now === 'ai_block'} reason={r.ai.reason} category={r.ai.category} />
  const [label, cls, hint] = NOW[r.now]
  const waiting = aiOn && !r.ai && (r.now === 'auto' || r.now === 'auto_marked')
  return (
    <div className="stack" style={{ gap: 4, alignItems: 'flex-start' }}>
      <span className={`tag ${cls}`}>{label}</span>
      {waiting && <span className="ai-queue">Esperando a IA</span>}
      {hint && <span className="ai-queue">{hint}</span>}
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
  // Refreshes by itself: blocks, releases and AI verdicts show up without reloading the page.
  const rows = useLoad(() => api<AutoRow[]>('/auto'), [], 5000)
  const settings = useLoad(() => api<Settings>('/settings'))
  const ai = useLoad(() => api<AiInfo>('/ai'), [], 5000)
  const [show, setShow] = useState<Show>('all')
  const shown = (rows.data ?? []).filter((r) => show === 'all' || (show === 'blocked') === BLOCKED.includes(r.now))
  const pager = usePager(shown, 'auto')
  const remove = async (r: AutoRow) => {
    try {
      const rule = await removeRule(r)
      toast(rule.domain === r.domain ? `Regra de ${r.domain} excluída` : `Regra de ${rule.domain} excluída (valia para ${r.domain})`)
      rows.reload()
    } catch (e) {
      toast((e as Error).message)
    }
  }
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
          {ai.data && <AiStatus ai={ai.data} waiting={rows.data?.filter((r) => (r.now === 'auto' || r.now === 'auto_marked') && !r.ai).length ?? 0} onDone={() => { rows.reload(); ai.reload() }} />}
        </div>
      )}
      <div className="row" style={{ marginBottom: 12 }}>
        <Seg label="Mostrar" value={show} onChange={(v) => { setShow(v); pager.setPage(1) }} options={[['all', 'Todos'], ['blocked', 'Bloqueados'], ['allowed', 'Liberados']]} />
      </div>
      <div className="table-wrap appear" style={{ '--d': '0.1s' } as React.CSSProperties}>
        {rows.data && rows.data.length > 0 && shown.length === 0 ? <Empty title={show === 'blocked' ? 'Nenhum bloqueado' : 'Nenhum liberado'}>Troque o filtro para ver os outros.</Empty> : rows.data && rows.data.length === 0 ? <Empty title="Nada detectado nos últimos 7 dias">Quando aparecer algo suspeito, ele entra aqui.</Empty> : (
          <table>
            <thead><tr><th>Domínio</th><th>Situação</th><th>Pontos</th><th>Consultas</th><th>Última vez</th><th /></tr></thead>
            <tbody>
              {pager.slice.map((r) => {
                const blocked = BLOCKED.includes(r.now)
                return (
                  <tr key={r.domain} style={r.now === 'none' ? { opacity: 0.6 } : undefined}>
                    <td className="domain">
                      {r.domain}
                      {r.ai && <div className="ai-reason">{r.ai.reason}</div>}
                    </td>
                    <td><Situation r={r} aiOn={aiOn} /></td>
                    <td className="num">{r.score || '·'}</td>
                    <td className="num dim">{fmtNum(r.count)}</td>
                    <td className="dim">{fmtAgo(r.last_ts)}</td>
                    <td className="actions"><div className="row" style={{ justifyContent: 'flex-end', gap: 6 }}><DomainActions domain={r.domain} blocked={blocked} onDone={(kind) => {
                      // Shows the new situation at once; the reload confirms it.
                      rows.setData((rows.data ?? []).map((x) => (x.domain === r.domain ? { ...x, now: kind === 'block' ? 'manual_block' : 'manual_allow' } : x)))
                      rows.reload()
                    }} />{(r.now === 'manual_block' || r.now === 'manual_allow') && <button type="button" className="btn btn-sm btn-ghost" title="Excluir a sua regra" aria-label={`Excluir a regra de ${r.domain}`} onClick={() => remove(r)}>{Icons.trash}</button>}</div></td>
                  </tr>
                )
              })}
            </tbody>
          </table>
        )}
      </div>
      <Pager pager={pager} />
    </>
  )
}
