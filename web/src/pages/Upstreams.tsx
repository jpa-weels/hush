import { useEffect, useState } from 'react'
import { api, type Upstream, type UpstreamKind } from '../api'
import { ErrorNote, PageHead, Switch, toast, useLoad } from '../components/ui'
import { Icons } from '../icons'
import { t } from '../i18n'

const kinds = (): Record<UpstreamKind, string> => ({ udp: t('Comum', 'Plain', 'Común'), doh: 'HTTPS (DoH)', dot: 'TLS (DoT)' })
const PLACEHOLDER: Record<UpstreamKind, string> = { udp: '1.1.1.1:53', doh: 'https://cloudflare-dns.com/dns-query@1.1.1.1', dot: 'one.one.one.one@1.1.1.1' }
type Probe = { ok: boolean; ms?: number; error?: string }
type Status = { fastest: boolean; upstreams: { name: string; ms: number | null; down: boolean; in_use: boolean }[] }

export function UpstreamsPage() {
  const saved = useLoad(() => api<Upstream[]>('/upstreams'))
  const presets = useLoad(() => api<Upstream[]>('/upstreams/presets'))
  const status = useLoad(() => api<Status>('/upstreams/status'), [], 10_000)
  const [list, setList] = useState<Upstream[]>([])
  const [probes, setProbes] = useState<Record<number, Probe | 'busy'>>({})
  const [error, setError] = useState<string | null>(null)
  const [dirty, setDirty] = useState(false)

  useEffect(() => { if (saved.data) setList(saved.data) }, [saved.data])

  const edit = (next: Upstream[]) => { setList(next); setDirty(true); setProbes({}) }
  const move = (i: number, d: number) => {
    const n = [...list]
    ;[n[i], n[i + d]] = [n[i + d], n[i]]
    edit(n)
  }
  const save = async () => {
    try {
      await api('/upstreams', { method: 'PUT', body: list })
      setDirty(false)
      setError(null)
      toast(t('DNS de saída salvo', 'Upstream DNS saved', 'DNS de salida guardado'))
      setTimeout(status.reload, 1500)
    } catch (e) {
      setError((e as Error).message)
    }
  }
  const setMode = async (fastest: boolean) => {
    try {
      await api('/upstreams/mode', { method: 'PUT', body: { fastest } })
      status.reload()
    } catch (e) {
      setError((e as Error).message)
    }
  }
  const fastest = status.data?.fastest ?? true
  const test = async (i: number) => {
    setProbes((p) => ({ ...p, [i]: 'busy' }))
    const r = await api<Probe>('/upstreams/test', { method: 'POST', body: list[i] }).catch((e) => ({ ok: false, error: (e as Error).message }))
    setProbes((p) => ({ ...p, [i]: r }))
  }

  return (
    <>
      <PageHead title={t('Para onde vão', 'Where the queries', 'Adónde van')} accent={t('as consultas', 'go', 'las consultas')} lede={t('O que não é bloqueado é perguntado a estes servidores. Se um falhar, o próximo responde na hora.', 'What is not blocked is asked to these servers. If one fails, the next one answers right away.', 'Lo que no se bloquea se pregunta a estos servidores. Si uno falla, el siguiente responde al instante.')}>
        <button className="btn btn-solid" disabled={!dirty} onClick={save}>{Icons.check}{t('Salvar', 'Save', 'Guardar')}</button>
      </PageHead>
      <ErrorNote error={error ?? saved.error} />
      <div className="stack appear" style={{ marginTop: error ? 14 : 0 }}>
        <div className="card row" style={{ justifyContent: 'space-between', gap: 16 }}>
          <div>
            <div style={{ fontWeight: 500 }}>{t('Usar o mais rápido', 'Use the fastest', 'Usar el más rápido')}</div>
            <div className="dim" style={{ fontSize: 12.5, marginTop: 2 }}>
              {fastest
                ? t('Cada consulta vai para o servidor que está respondendo mais rápido. O Hush mede todos a cada minuto.', 'Each query goes to the server that is answering fastest. Hush measures them all every minute.', 'Cada consulta va al servidor que responde más rápido. Hush los mide todos cada minuto.')
                : t('Desligado: as consultas vão para o primeiro da lista. Os outros ficam de reserva.', 'Off: queries go to the first one on the list. The others stay as backup.', 'Desactivado: las consultas van al primero de la lista. Los demás quedan de reserva.')}
            </div>
          </div>
          <Switch checked={fastest} label={t('Usar o mais rápido', 'Use the fastest', 'Usar el más rápido')} onChange={setMode} />
        </div>
        {list.map((u, i) => {
          const p = probes[i]
          const st = !dirty ? status.data?.upstreams[i] : undefined
          return (
            <div key={i} className="card row" style={{ alignItems: 'flex-end' }}>
              <div className="num dim" style={{ width: 22, paddingBottom: 8 }}>{i + 1}</div>
              <div className="field" style={{ flex: '1 1 160px' }}>
                <label>{t('Nome', 'Name', 'Nombre')}</label>
                <input className="input" value={u.name} onChange={(e) => edit(list.map((x, j) => (j === i ? { ...x, name: e.target.value } : x)))} />
              </div>
              <div className="field">
                <label>{t('Tipo', 'Type', 'Tipo')}</label>
                <select className="select" value={u.kind} onChange={(e) => edit(list.map((x, j) => (j === i ? { ...x, kind: e.target.value as UpstreamKind } : x)))}>
                  {Object.entries(kinds()).map(([k, l]) => <option key={k} value={k}>{l}</option>)}
                </select>
              </div>
              <div className="field" style={{ flex: '3 1 280px' }}>
                <label>{t('Endereço', 'Address', 'Dirección')}</label>
                <input className="input" value={u.addr} placeholder={PLACEHOLDER[u.kind]} onChange={(e) => edit(list.map((x, j) => (j === i ? { ...x, addr: e.target.value } : x)))} />
              </div>
              <div className="row" style={{ gap: 4 }}>
                <button className="btn btn-sm" onClick={() => test(i)} disabled={p === 'busy'}>{Icons.bolt}{t('Testar', 'Test', 'Probar')}</button>
                <button className="btn btn-sm btn-ghost" aria-label={t('Subir', 'Move up', 'Subir')} disabled={i === 0} onClick={() => move(i, -1)}>{Icons.up}</button>
                <button className="btn btn-sm btn-ghost" aria-label={t('Descer', 'Move down', 'Bajar')} disabled={i === list.length - 1} onClick={() => move(i, 1)}>{Icons.down}</button>
                <button className="btn btn-sm btn-ghost" aria-label={t('Remover', 'Remove', 'Quitar')} disabled={list.length === 1} onClick={() => edit(list.filter((_, j) => j !== i))}>{Icons.trash}</button>
              </div>
              {st && (
                <div style={{ flexBasis: '100%', paddingLeft: 32, fontSize: 13, display: 'flex', gap: 8, alignItems: 'center' }}>
                  {st.in_use && <span className="tag tag-allowed">{Icons.check}{t('Em uso', 'In use', 'En uso')}</span>}
                  <span className={st.down ? 'error-text' : 'dim'}>
                    {st.down ? t('Sem resposta no último teste', 'No answer in the last test', 'Sin respuesta en la última prueba') : st.ms != null ? t(`Média de ${st.ms} ms`, `Average ${st.ms} ms`, `Promedio de ${st.ms} ms`) : t('Medindo', 'Measuring', 'Midiendo')}
                  </span>
                </div>
              )}
              {p && p !== 'busy' && (
                <div style={{ flexBasis: '100%', paddingLeft: 32, fontSize: 13 }} className={p.ok ? '' : 'error-text'}>
                  {p.ok ? <span className="tag tag-allowed">{Icons.check}{t(`Respondeu em ${p.ms} ms`, `Answered in ${p.ms} ms`, `Respondió en ${p.ms} ms`)}</span> : t(`Não respondeu: ${p.error}`, `No answer: ${p.error}`, `No respondió: ${p.error}`)}
                </div>
              )}
            </div>
          )
        })}
        <div className="card">
          <h2 className="section">{t('Adicionar', 'Add', 'Añadir')} <span>{t('um clique', 'one click', 'un clic')}</span></h2>
          <div className="row" style={{ gap: 8 }}>
            {presets.data?.map((p) => (
              <button key={p.name} className="btn btn-sm" onClick={() => edit([...list, p])}>{Icons.plus}{p.name}</button>
            ))}
            <button className="btn btn-sm btn-ghost" onClick={() => edit([...list, { name: t('Novo', 'New', 'Nuevo'), kind: 'udp', addr: '' }])}>{Icons.plus}{t('Outro', 'Other', 'Otro')}</button>
          </div>
          <p className="dim" style={{ fontSize: 12.5, marginTop: 12 }}>{t('HTTPS e TLS escondem suas consultas do provedor de internet. Informe o IP junto, depois do @.', 'HTTPS and TLS hide your queries from your internet provider. Add the IP too, after the @.', 'HTTPS y TLS ocultan tus consultas al proveedor de internet. Escribe la IP también, después de la @.')}</p>
        </div>
      </div>
    </>
  )
}
