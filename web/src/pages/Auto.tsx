import { useState } from 'react'
import { api, type AiInfo, type AutoNow, type AutoRow, type Settings } from '../api'
import { AiSeal, DomainActions, Empty, ErrorNote, PageHead, Pager, Seg, toast, useLoad, usePager } from '../components/ui'
import { fmtAgo, fmtNum } from '../format'
import { navigate } from '../router'
import { Icons } from '../icons'
import { t } from '../i18n'

const nowLabels = (): Record<AutoNow, [string, string, string?]> => ({
  manual_block: [t('Bloqueado por você', 'Blocked by you', 'Bloqueado por ti'), 'tag-blocked'],
  manual_allow: [t('Liberado por você', 'Allowed by you', 'Permitido por ti'), 'tag-allowed'],
  category: [t('Bloqueado pela categoria', 'Blocked by a category', 'Bloqueado por una categoría'), 'tag-blocked'],
  list: [t('Bloqueado pela lista', 'Blocked by a list', 'Bloqueado por una lista'), 'tag-blocked'],
  list_exception: [t('Liberado pela lista', 'Allowed by a list', 'Permitido por una lista'), 'tag-allowed'],
  ai_block: ['', ''],
  ai_allow: ['', ''],
  auto: [t('Bloqueado pelo Automático', 'Blocked by Automatic', 'Bloqueado por Automático'), 'tag-auto'],
  auto_marked: [t('Suspeito (só marcado)', 'Suspicious (only marked)', 'Sospechoso (solo marcado)'), 'tag-auto'],
  none: [t('Liberado', 'Allowed', 'Permitido'), 'tag-allowed', t('Foi bloqueado antes por engano. Hoje passa normal.', 'It was blocked by mistake before. Now it goes through normally.', 'Antes se bloqueó por error. Ahora pasa normal.')],
})

const BLOCKED: AutoNow[] = ['manual_block', 'category', 'list', 'ai_block', 'auto']
type Show = 'all' | 'blocked' | 'allowed'


function Situation({ r, aiOn }: { r: AutoRow; aiOn: boolean }) {
  if ((r.now === 'ai_block' || r.now === 'ai_allow') && r.ai) return <AiSeal block={r.now === 'ai_block'} reason={r.ai.reason} category={r.ai.category} />
  const [label, cls, hint] = nowLabels()[r.now]
  const waiting = aiOn && !r.ai && (r.now === 'auto' || r.now === 'auto_marked')
  return (
    <div className="stack" style={{ gap: 4, alignItems: 'flex-start' }}>
      <span className={`tag ${cls}`}>{label}</span>
      {waiting && <span className="ai-queue">{t('Esperando a IA', 'Waiting for the AI', 'Esperando a la IA')}</span>}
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
      toast(r.reviewed ? (r.reviewed === 1 ? t('A IA analisou 1 domínio', 'The AI reviewed 1 domain', 'La IA analizó 1 dominio') : t(`A IA analisou ${r.reviewed} domínios`, `The AI reviewed ${r.reviewed} domains`, `La IA analizó ${r.reviewed} dominios`)) : t('Nada novo para analisar', 'Nothing new to review', 'Nada nuevo para analizar'))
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
        <h2 className="section" style={{ marginBottom: 4 }}>{t('Revisão pela IA', 'AI review', 'Revisión con IA')}</h2>
        <p className="dim" style={{ fontSize: 13 }}>
          {on
            ? <>{t(`A OpenAI (${ai.model}) confere cada domínio que o Automático pega e decide se fica bloqueado.`, `OpenAI (${ai.model}) checks each domain Automatic catches and decides if it stays blocked.`, `OpenAI (${ai.model}) revisa cada dominio que atrapa Automático y decide si queda bloqueado.`)}{' '}
              {t(`${fmtNum(ai.verdicts)} já analisados`, `${fmtNum(ai.verdicts)} already reviewed`, `${fmtNum(ai.verdicts)} ya analizados`)}{ai.pending ? t(`, ${ai.pending} na fila`, `, ${ai.pending} in the queue`, `, ${ai.pending} en la cola`) : ''}.</>
            : t('Desligada. Com ela ligada, a OpenAI confere o que o Automático pega e libera o que for serviço normal.', 'Off. When it is on, OpenAI checks what Automatic catches and allows what is a normal service.', 'Apagada. Con ella encendida, OpenAI revisa lo que atrapa Automático y permite lo que sea un servicio normal.')}
        </p>
        {on && ai.last_error && <p className="error-text" style={{ fontSize: 13, marginTop: 6 }}>{t('Último erro:', 'Last error:', 'Último error:')} {ai.last_error}</p>}
      </div>
      <div className="row" style={{ gap: 8 }}>
        {on && waiting > 0 && <button className="btn btn-solid" disabled={busy} onClick={analyze}>{busy ? t('Analisando…', 'Reviewing…', 'Analizando…') : t(`Analisar agora (${waiting})`, `Review now (${waiting})`, `Analizar ahora (${waiting})`)}</button>}
        <button className="btn btn-ghost" onClick={() => navigate('/configuracoes')}>{on ? t('Ajustar', 'Adjust', 'Ajustar') : t('Ligar em Configurações', 'Turn on in Settings', 'Activar en Configuración')}</button>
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
      await api('/auto/dismiss', { method: 'POST', body: { domain: r.domain } })
      rows.setData((rows.data ?? []).filter((x) => x.domain !== r.domain))
      toast(t(`${r.domain} saiu da lista e ficou sem bloqueio`, `${r.domain} left the list and is no longer blocked`, `${r.domain} salió de la lista y quedó sin bloqueo`))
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
      toast(t('Detecção automática atualizada', 'Automatic detection updated', 'Detección automática actualizada'))
    } catch (e) {
      toast((e as Error).message)
    }
  }

  return (
    <>
      <PageHead title={t('Detecção', 'Automatic', 'Detección')} accent={t('automática', 'detection', 'automática')} lede={t('Domínios que não estão em lista nenhuma, mas têm cara de anúncio ou rastreador pelo nome.', 'Domains that are on no list, but look like ads or trackers by their name.', 'Dominios que no están en ninguna lista, pero por el nombre parecen anuncios o rastreadores.')} />
      <ErrorNote error={rows.error ?? settings.error ?? ai.error} />
      {s && (
        <div className="card stack appear" style={{ marginBottom: 16 }}>
          <div className="row">
            <div style={{ flex: '1 1 260px' }}>
              <h2 className="section" style={{ marginBottom: 4 }}>{t('Modo', 'Mode', 'Modo')}</h2>
              <p className="dim" style={{ fontSize: 13 }}>{t('Só marcar mostra no log sem bloquear. Bom para testar antes.', 'Mark only shows it in the log without blocking. Good for testing first.', 'Solo marcar lo muestra en el registro sin bloquear. Bueno para probar antes.')}</p>
            </div>
            <Seg label={t('Modo', 'Mode', 'Modo')} value={s.auto.mode} onChange={(mode) => save({ ...s, auto: { ...s.auto, mode } })} options={[['block', t('Bloquear', 'Block', 'Bloquear')], ['mark_only', t('Só marcar', 'Mark only', 'Solo marcar')], ['off', t('Desligado', 'Off', 'Apagado')]]} />
          </div>
          <div className="row">
            <div style={{ flex: '1 1 260px' }}>
              <h2 className="section" style={{ marginBottom: 4 }}>{t('Rigor', 'Strictness', 'Rigor')}</h2>
              <p className="dim" style={{ fontSize: 13 }}>{t('No Normal, o nome precisa de dois sinais para bloquear. O Rigoroso bloqueia com um só e erra mais.', 'On Normal, the name needs two signs to be blocked. Strict blocks with just one and makes more mistakes.', 'En Normal, el nombre necesita dos señales para bloquear. Estricto bloquea con una sola y se equivoca más.')}</p>
            </div>
            <Seg label={t('Rigor', 'Strictness', 'Rigor')} value={String(s.auto.threshold)} onChange={(v) => save({ ...s, auto: { ...s.auto, threshold: Number(v) } })} options={[['80', t('Leve', 'Light', 'Leve')], ['60', 'Normal'], ['40', t('Rigoroso', 'Strict', 'Estricto')]]} />
          </div>
          {ai.data && <AiStatus ai={ai.data} waiting={rows.data?.filter((r) => (r.now === 'auto' || r.now === 'auto_marked') && !r.ai).length ?? 0} onDone={() => { rows.reload(); ai.reload() }} />}
        </div>
      )}
      <div className="row" style={{ marginBottom: 12 }}>
        <Seg label={t('Mostrar', 'Show', 'Mostrar')} value={show} onChange={(v) => { setShow(v); pager.setPage(1) }} options={[['all', t('Todos', 'All', 'Todos')], ['blocked', t('Bloqueados', 'Blocked', 'Bloqueados')], ['allowed', t('Liberados', 'Allowed', 'Permitidos')]]} />
      </div>
      <div className="table-wrap appear" style={{ '--d': '0.1s' } as React.CSSProperties}>
        {rows.data && rows.data.length > 0 && shown.length === 0 ? <Empty title={show === 'blocked' ? t('Nenhum bloqueado', 'None blocked', 'Ninguno bloqueado') : t('Nenhum liberado', 'None allowed', 'Ninguno permitido')}>{t('Troque o filtro para ver os outros.', 'Change the filter to see the others.', 'Cambia el filtro para ver los demás.')}</Empty> : rows.data && rows.data.length === 0 ? <Empty title={t('Nada detectado nos últimos 7 dias', 'Nothing detected in the last 7 days', 'Nada detectado en los últimos 7 días')}>{t('Quando aparecer algo suspeito, ele entra aqui.', 'When something suspicious shows up, it lands here.', 'Cuando aparezca algo sospechoso, entra aquí.')}</Empty> : (
          <table>
            <thead><tr><th>{t('Domínio', 'Domain', 'Dominio')}</th><th>{t('Situação', 'Status', 'Estado')}</th><th>{t('Pontos', 'Score', 'Puntos')}</th><th>{t('Consultas', 'Queries', 'Consultas')}</th><th>{t('Última vez', 'Last time', 'Última vez')}</th><th /></tr></thead>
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
                    }} /><button type="button" className="btn btn-sm btn-ghost" title={t('Tirar da lista e deixar sem bloqueio', 'Take it off the list and leave it unblocked', 'Quitar de la lista y dejar sin bloqueo')} aria-label={t(`Excluir ${r.domain} da lista`, `Remove ${r.domain} from the list`, `Quitar ${r.domain} de la lista`)} onClick={() => remove(r)}>{Icons.trash}</button></div></td>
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
