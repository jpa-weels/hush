import { PageHead } from '../components/ui'
import { t } from '../i18n'

const steps = (): { title: string; body: string[] }[] => [
  {
    title: t('Usar na casa toda', 'Use it in the whole home', 'Usar en toda la casa'),
    body: [
      t('Entre na página do seu roteador e procure por DHCP ou DNS da rede local.', "Open your router's page and look for DHCP or local network DNS.", 'Entra en la página de tu router y busca DHCP o DNS de la red local.'),
      t('Coloque o IP deste servidor como DNS principal.', "Set this server's IP as the primary DNS.", 'Pon la IP de este servidor como DNS principal.'),
      t('Deixe o DNS secundário vazio ou repita o mesmo IP. Se puser um DNS público como o 8.8.8.8, parte das consultas passa sem bloqueio.', 'Leave the secondary DNS empty or repeat the same IP. If you set a public DNS like 8.8.8.8, part of the queries get through unblocked.', 'Deja el DNS secundario vacío o repite la misma IP. Si pones un DNS público como 8.8.8.8, parte de las consultas pasa sin bloqueo.'),
      t('Desligue e ligue o Wi-Fi dos aparelhos para pegarem o novo DNS.', 'Turn the Wi-Fi on the devices off and on so they pick up the new DNS.', 'Apaga y enciende el Wi-Fi de los dispositivos para que tomen el nuevo DNS.'),
    ],
  },
  {
    title: 'IPv6',
    body: [
      t('Alguns roteadores anunciam o próprio DNS por IPv6. Aí os aparelhos podem escapar do bloqueio.', 'Some routers announce their own DNS over IPv6. Then devices can slip past the block.', 'Algunos routers anuncian su propio DNS por IPv6. Así los dispositivos pueden escapar del bloqueo.'),
      t('Se isso acontecer, procure a opção de DNS do IPv6 (RDNSS ou DHCPv6) e coloque o IPv6 deste servidor, ou desligue o anúncio de DNS.', "If that happens, look for the IPv6 DNS option (RDNSS or DHCPv6) and set this server's IPv6, or turn off the DNS announcement.", 'Si pasa, busca la opción de DNS de IPv6 (RDNSS o DHCPv6) y pon la IPv6 de este servidor, o apaga el anuncio de DNS.'),
    ],
  },
  {
    title: t('Aparelhos com DNS próprio', 'Devices with their own DNS', 'Dispositivos con DNS propio'),
    body: [
      t('Android: em Configurações, Rede, DNS privado, escolha Desativado ou Automático.', 'Android: in Settings, Network, Private DNS, choose Off or Automatic.', 'Android: en Ajustes, Red, DNS privado, elige Desactivado o Automático.'),
      t('Chrome e Edge: em Configurações, Privacidade, desative Usar DNS seguro.', 'Chrome and Edge: in Settings, Privacy, turn off Use secure DNS.', 'Chrome y Edge: en Configuración, Privacidad, desactiva Usar DNS seguro.'),
      t('Firefox: em Configurações, Privacidade, DNS via HTTPS, escolha Desativado.', 'Firefox: in Settings, Privacy, DNS over HTTPS, choose Off.', 'Firefox: en Ajustes, Privacidad, DNS sobre HTTPS, elige Desactivado.'),
      t('Com isso ligado, o aparelho pergunta direto para fora e nada é bloqueado.', 'With that on, the device asks outside directly and nothing is blocked.', 'Con eso activado, el dispositivo pregunta directo afuera y no se bloquea nada.'),
    ],
  },
  {
    title: t('O que dá e o que não dá para bloquear', 'What can and cannot be blocked', 'Lo que se puede y no se puede bloquear'),
    body: [
      t('Dá para bloquear domínios inteiros de anúncio e rastreamento, como doubleclick.net.', 'Whole ad and tracking domains can be blocked, like doubleclick.net.', 'Se pueden bloquear dominios enteros de anuncios y rastreo, como doubleclick.net.'),
      t('Não dá para bloquear anúncio que vem do mesmo domínio do conteúdo, como no YouTube e no Instagram. Para isso, só extensão no navegador.', 'Ads that come from the same domain as the content, like on YouTube and Instagram, cannot be blocked. For that you need a browser extension.', 'No se pueden bloquear anuncios que vienen del mismo dominio que el contenido, como en YouTube e Instagram. Para eso, solo una extensión del navegador.'),
      t('Se um site quebrar, abra o Realtime, ache o domínio bloqueado e clique em Liberar.', 'If a site breaks, open Realtime, find the blocked domain and click Allow.', 'Si un sitio se rompe, abre Realtime, busca el dominio bloqueado y haz clic en Permitir.'),
    ],
  },
]

export function HelpPage() {
  return (
    <>
      <PageHead title={t('Como', 'How to', 'Cómo')} accent={t('começar', 'start', 'empezar')} lede={t('Três ajustes fazem o bloqueio valer para todos os aparelhos.', 'Three settings make blocking apply to every device.', 'Tres ajustes hacen que el bloqueo valga para todos los dispositivos.')} />
      <div className="grid grid-2 appear">
        {steps().map((s, i) => (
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
