import { PageHead } from '../components/ui'

const STEPS: { title: string; body: string[] }[] = [
  {
    title: 'Usar na casa toda',
    body: [
      'Entre na página do seu roteador e procure por DHCP ou DNS da rede local.',
      'Coloque o IP deste servidor como DNS principal.',
      'Deixe o DNS secundário vazio ou repita o mesmo IP. Se puser um DNS público como o 8.8.8.8, parte das consultas passa sem bloqueio.',
      'Desligue e ligue o Wi-Fi dos aparelhos para pegarem o novo DNS.',
    ],
  },
  {
    title: 'IPv6',
    body: [
      'Alguns roteadores anunciam o próprio DNS por IPv6. Aí os aparelhos podem escapar do bloqueio.',
      'Se isso acontecer, procure a opção de DNS do IPv6 (RDNSS ou DHCPv6) e coloque o IPv6 deste servidor, ou desligue o anúncio de DNS.',
    ],
  },
  {
    title: 'Aparelhos com DNS próprio',
    body: [
      'Android: em Configurações, Rede, DNS privado, escolha Desativado ou Automático.',
      'Chrome e Edge: em Configurações, Privacidade, desative Usar DNS seguro.',
      'Firefox: em Configurações, Privacidade, DNS via HTTPS, escolha Desativado.',
      'Com isso ligado, o aparelho pergunta direto para fora e nada é bloqueado.',
    ],
  },
  {
    title: 'O que dá e o que não dá para bloquear',
    body: [
      'Dá para bloquear domínios inteiros de anúncio e rastreamento, como doubleclick.net.',
      'Não dá para bloquear anúncio que vem do mesmo domínio do conteúdo, como no YouTube e no Instagram. Para isso, só extensão no navegador.',
      'Se um site quebrar, abra o Realtime, ache o domínio bloqueado e clique em Liberar.',
    ],
  },
]

export function HelpPage() {
  return (
    <>
      <PageHead title="Como" accent="começar" lede="Três ajustes fazem o bloqueio valer para todos os aparelhos." />
      <div className="grid grid-2 appear">
        {STEPS.map((s, i) => (
          <section key={s.title} className="card">
            <h2 className="section"><span style={{ color: 'var(--faint)' }} className="num">{String(i + 1).padStart(2, '0')}</span></h2>
            <h3 style={{ fontSize: 18, fontWeight: 500, letterSpacing: '-0.03em', marginBottom: 12 }}>{s.title}</h3>
            <ul style={{ paddingLeft: 18, display: 'flex', flexDirection: 'column', gap: 8, color: 'var(--text-2)' }}>
              {s.body.map((b) => <li key={b}>{b}</li>)}
            </ul>
          </section>
        ))}
      </div>
    </>
  )
}
