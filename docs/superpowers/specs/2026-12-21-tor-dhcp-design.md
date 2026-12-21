# Aba Tor: aparelhos escolhidos saem pela rede Tor (com DHCP no addns) — Design

Data: 2026-12-21
Status: pronto para aprovação
Ponto de retorno: tag git `antes-do-tor` (commit 956f4cf)

## 1. Intenção

O usuário quer **esconder do provedor de internet** a navegação de aparelhos
escolhidos (ex.: o PC dele). Marcando um aparelho na nova aba **Tor** do painel,
todo o tráfego daquele aparelho (todos os sites e apps) passa a sair pela rede
Tor. O provedor passa a ver só uma conexão criptografada; com as pontes obfs4 ou
Snowflake ligadas, não vê nem que é Tor.

O aparelho não é configurado à mão: o addns passa a ser o **servidor DHCP** da
casa (no lugar do roteador) e entrega, só para os aparelhos marcados, o próprio
servidor como gateway. Os demais recebem o roteador como gateway e seguem como
hoje.

## 2. Objetivos

1. Servidor DHCP (IPv4) dentro do addns, configurável no painel, com IP fixo por aparelho (pelo MAC).
2. Tor gerenciado pelo addns: liga, desliga, mostra o estado, troca de identidade.
3. Três modos de conexão ao Tor: direto, Snowflake, obfs4 (pontes coladas pelo usuário).
4. Por aparelho, uma chave "Pelo Tor". Ligada: todo TCP do aparelho entra no Tor, o DNS dele vai pelo Tor, o resto (UDP) é barrado.
5. Sem vazamento: se o Tor cair, o aparelho marcado fica sem internet; nunca volta sozinho para a rede comum.
6. Botão "Testar" que confirma, pelo próprio Tor, que a saída é Tor e mostra o IP de saída.
7. Bloqueio de anúncios continua valendo para aparelhos pelo Tor.

## 3. Não objetivos (por enquanto)

- Anonimato contra os sites (logins, cookies, impressão digital do navegador). Para isso existe o Tor Browser.
- Esconder a navegação de quem tem acesso ao painel: o Log continua registrando os aparelhos marcados.
- UDP pelo Tor (chamadas, jogos). O Tor não transporta UDP.
- DHCPv6 e roteamento IPv6.
- Aparelhos com IP fixo configurado à mão (fora do DHCP).
- Rodar no Docker Desktop (Windows/Mac). Só servidor Linux.

## 4. Anti-objetivos (seria fracasso mesmo funcionando)

- A casa ficar sem internet porque o addns virou DHCP.
- Dois servidores DHCP ativos ao mesmo tempo na rede (o do roteador e o do addns).
- Um aparelho marcado vazar tráfego para o provedor sem aviso: quando o Tor cai, por UDP ou por IPv6.
- Aparelhos que não foram marcados ficarem mais lentos ou dependentes do Tor.

## 5. Restrições

- Servidor Linux, **ligado por cabo e com IP fixo fora da faixa do DHCP** (o painel confere antes de ligar o DHCP), com `network_mode: host` (Docker) ou systemd; precisa de `CAP_NET_ADMIN` e `CAP_NET_RAW` além do `CAP_NET_BIND_SERVICE` atual.
- Tor e transportes vêm do **Tor Expert Bundle** oficial (tor + lyrebird para obfs4 + snowflake-client + `pt_config.json` com as linhas de ponte padrão atuais), baixado e com hash conferido no build da imagem. Motivo: o `snowflake-client` 2.5.1 do Debian 12 pode não aceitar a linha de ponte atual. `nftables` vem do Debian.
- O usuário precisa desligar o DHCP do roteador (o painel orienta e verifica).
- Mesmas regras do projeto: Rust, painel em pt-BR com frases curtas e sem jargão, sem travessão no texto corrido, TDD.

## 6. Abordagens consideradas

- **A. Gateway manual no aparelho.** Usuário troca o gateway no aparelho uma vez; servidor faz o resto. Simples e afeta só quem foi marcado. Exige mexer em cada aparelho.
- **B. addns vira o DHCP da casa (escolhida pelo usuário).** Nada a configurar no aparelho; o servidor entrega o gateway certo para cada um. Custo: desligar o DHCP do roteador e o servidor vira peça central da rede.
- **C. Proxy (SOCKS).** Só apps que respeitam proxy passam; o resto vaza. Não atende "todo o tráfego".

O usuário escolheu **B**, com as pontes **obfs4 e Snowflake**.

## 7. O que foi decidido (pelo usuário)

- Objetivo: esconder do provedor; o aparelho inteiro passa pelo Tor.
- Caminho B (DHCP no addns).
- Pontes obfs4 e Snowflake disponíveis.
- Ponto de retorno em git antes da mudança (feito: tag `antes-do-tor`).
- O addns roda no servidor Linux ligado ao roteador por cabo, com IP fixo. O PC a esconder é outro aparelho da rede.
- Roteador: TP-Link Archer C6 v2.0, que permite desligar o DHCP (Avançado > Rede > Servidor DHCP) e o IPv6 (Avançado > IPv6). A Ajuda e a aba Tor citam esses caminhos.

## 8. Design

### 8.1 Como o tráfego anda

```
Aparelho comum:  DHCP do addns → gateway = roteador, DNS = addns  (igual a hoje)
Aparelho Tor:    DHCP do addns → gateway = servidor, DNS = addns
                 TCP  → nftables redireciona → Tor TransPort (127.0.0.1:9040) → rede Tor
                 DNS  → addns → (bloqueio) → Tor DNSPort (127.0.0.1:9053)
                 UDP e o resto → descartado no servidor
```

O TCP de aparelho marcado é redirecionado para o próprio Tor local, e o resto
do tráfego dele cai na regra de descarte. Por isso, se o Tor cair, o aparelho
marcado simplesmente fica sem conexão (anti-objetivo de vazamento).

**Aparelho que ainda usa o servidor como gateway sem estar marcado** (acabou de
ser desmarcado, ou o Tor/aba foram desligados, e a concessão ainda não
renovou): o servidor encaminha o tráfego dele normalmente, com `ip_forward` e
NAT (masquerade) na tabela própria do addns. Assim "voltar ao normal" vale na
hora, sem esperar a concessão. Ao marcar, o DNS já vai pelo Tor na hora e o TCP
assim que o aparelho renovar; o painel mostra "Reconecte o Wi-Fi do aparelho
para valer agora" até a concessão renovar com o gateway novo.

### 8.2 DHCP

- Servidor DHCPv4 na porta 67/UDP, implementado no addns com o crate `dhcproto` (parse e montagem das mensagens). Responde DISCOVER/REQUEST/RELEASE/DECLINE/INFORM.
- Configuração (no painel, guardada no SQLite): faixa de IPs (início e fim), gateway da rede (IP do roteador), máscara, tempo de concessão. O painel sugere tudo a partir do IP do servidor (ex.: servidor 192.168.1.10 → faixa 192.168.1.100 a .199, gateway 192.168.1.1, máscara /24, concessão 12 h).
- Opções entregues: máscara, gateway (roteador, ou o servidor se o MAC estiver marcado para Tor), DNS = servidor, tempo de concessão, nome de domínio local não entregue.
- Cada MAC recebe sempre o mesmo IP (tabela `dhcp_leases`: mac, ip, hostname, expira). Na primeira vez, se o aparelho pedir o IP que já usava (opção 50) e ele estiver livre na sub-rede, o addns aceita, para os nomes em Aparelhos (guardados por IP) não se perderem na troca. O nome do aparelho (opção 12) preenche o nome em Aparelhos quando o usuário ainda não deu um.
- **Concessão longa (12 h) como proteção:** se o addns cair, os aparelhos comuns continuam com o roteador de gateway até a concessão vencer; só aparelhos novos ou renovações ficam sem IP.
- **Antes de ligar:** o painel faz uma sonda (envia um DHCPDISCOVER e escuta 3 s). Se outro servidor DHCP responder, mostra "O roteador ainda está distribuindo IPs. Desligue o DHCP dele antes" e não liga. Enquanto ligado, a mesma verificação roda a cada 10 min e o painel avisa se aparecer outro servidor.
- **Botão "Desligar DHCP"** com o aviso de religar o DHCP do roteador.
- Interface de rede: a que tem o IP do servidor na faixa configurada; respostas em broadcast pela porta 68, conforme a RFC 2131.

### 8.3 Tor

- O addns roda o `tor` como processo filho, com `torrc` gerado em `data/tor/torrc` e dados em `data/tor/`. Reinicia o Tor quando o modo muda; se o Tor morrer, tenta de novo com espera crescente (5 s, 10 s, até 1 min) e o painel mostra o estado.
- `torrc` gerado: `SocksPort 127.0.0.1:9050`, `TransPort 127.0.0.1:9040`, `DNSPort 127.0.0.1:9053`, `ControlPort 127.0.0.1:9051` com `CookieAuthentication 1`, `AutomapHostsOnResolve 1`, `ClientOnly 1`.
- Modos:
  - **Direto**: sem pontes.
  - **Snowflake**: `UseBridges 1`, `ClientTransportPlugin snowflake exec <bundle>/snowflake-client`, com as linhas Snowflake do `pt_config.json` do bundle.
  - **obfs4**: `UseBridges 1`, `ClientTransportPlugin obfs4 exec <bundle>/lyrebird`. Por padrão usa as pontes obfs4 embutidas no `pt_config.json`; o usuário pode colar as suas (de bridges.torproject.org), que substituem as embutidas. Validação: cada linha começa com `obfs4 ` e tem IP:porta e fingerprint.
- Estado pela porta de controle: progresso de conexão (`GETINFO status/bootstrap-phase`), pronto ou não.
- **Nova identidade**: `SIGNAL NEWNYM`.
- **Testar**: o addns faz uma requisição a `https://check.torproject.org/api/ip` pelo SocksPort e mostra `IsTor` e o IP de saída.

### 8.4 Roteamento (nftables)

- Uma tabela própria, `inet addns_tor`, recriada inteira a cada mudança (`nft -f`), com um conjunto `tor_clients` (IPv4) contendo os IPs concedidos aos MACs marcados.
- `prerouting` (nat): de `@tor_clients`, TCP com destino diferente do próprio servidor → `redirect to :9040`.
- `input`/`forward` (filter): de `@tor_clients`, tudo que não for TCP redirecionado, DNS (53) para o servidor, DHCP (67) ou o painel → `drop`. A regra de descarte do `forward` vem antes de qualquer encaminhamento, então o NAT abaixo nunca vale para aparelho marcado.
- `postrouting` (nat): o que vier da rede local e não for de `@tor_clients` → `masquerade` (aparelhos desmarcados ainda com o servidor de gateway). O addns liga `net.ipv4.ip_forward=1` quando a aba Tor está ativa.
- Ao desligar o Tor ou a aba, a tabela é removida. Ao encerrar o addns, também.
- O texto do ruleset é gerado por função pura (testável).

### 8.5 DNS dos aparelhos Tor

O forwarder escolhe por cliente: se o IP de origem está em `tor_clients`, a
consulta liberada vai para o DNSPort do Tor (127.0.0.1:9053) em vez dos DNS de
saída configurados. Bloqueio, cache e Log funcionam igual.

### 8.6 IPv6 (vazamento)

Se o roteador anuncia IPv6, um aparelho marcado pode sair por IPv6 direto pelo
roteador, sem passar pelo servidor (e ainda pode receber o DNS do roteador pelo
anúncio, fugindo do Log e do bloqueio). O addns não controla isso. Mitigação:
o addns escuta os anúncios de roteador IPv6 (Router Advertisement, ICMPv6 tipo
134) com socket raw (`CAP_NET_RAW`). Se houver anúncio com prefixo global, a
aba Tor mostra em destaque: "Sua rede tem IPv6. Aparelhos marcados podem sair
sem o Tor. Desligue o IPv6 no roteador", e ao marcar um aparelho pede
confirmação. A Ajuda explica como desligar.

### 8.7 Painel: aba "Tor"

Nova entrada no menu, depois de "DNS de saída". Três blocos, de cima para baixo:

1. **Distribuição de IPs (DHCP)**: estado (ligado/desligado, quantos aparelhos), configuração com valores sugeridos, botão "Ligar DHCP" (com a sonda) e "Desligar DHCP". Enquanto o DHCP estiver desligado, os blocos 2 e 3 explicam que é o primeiro passo.
2. **Conexão Tor**: chave geral, modo (Direto / Snowflake / obfs4 com caixa para colar as pontes), estado ("Conectando 45%", "Conectado"), botões "Testar" (mostra "Saindo pelo Tor, IP 185.x.x.x") e "Nova identidade".
3. **Aparelhos**: lista das concessões do DHCP (nome, IP, MAC, visto por último), cada uma com a chave "Pelo Tor". Aparelho marcado mostra "Reconecte o Wi-Fi do aparelho para valer agora" até ele renovar a concessão.

Servidor sem suporte (sem `nft` ou sem permissão, como no Docker Desktop):
a aba mostra "Esta função precisa do servidor Linux com permissão de rede" e
mais nada.

### 8.8 Deploy

- Dockerfile: instalar `tor obfs4proxy snowflake-client nftables`.
- `docker-compose.yml`: `cap_add: [NET_ADMIN, NET_RAW]`.
- `addns.service`: `AmbientCapabilities` e `CapabilityBoundingSet` com `CAP_NET_ADMIN CAP_NET_RAW`.
- README: seção "Tor" com o passo de desligar o DHCP do roteador.

### 8.9 Testes

- Unitários: montagem das respostas DHCP (gateway certo por MAC, IP fixo por MAC, faixa esgotada, NAK para IP fora da faixa), geração do `torrc` por modo, validação das linhas obfs4, geração do ruleset nft, escolha do forwarder por cliente.
- Integração (Docker Linux, rede própria): um container com addns e outro cliente com `udhcpc` recebem IP e gateway certos; com o cliente marcado, `curl https://check.torproject.org/api/ip` responde `IsTor: true`, e com o Tor parado o curl falha (sem vazamento).

## 9. Chamadas minhas (não confirmadas pelo usuário)

- DHCP implementado dentro do addns (crate `dhcproto`) em vez de controlar um `dnsmasq` externo: um processo só e configuração no mesmo painel.
- Concessão padrão de 12 h, pensada para o servidor cair sem derrubar a casa na hora.
- Aparelho identificado pelo MAC (o DHCP só conhece o MAC). Celular com "MAC aleatório" mantém o mesmo MAC por rede Wi-Fi, então continua funcionando.
- Tor gerenciado como processo filho do addns, e não como serviço separado, para ligar, desligar e mostrar estado pelo painel.
- O Log continua registrando os aparelhos pelo Tor (o objetivo é o provedor, não quem administra o painel).
- IPv6: aviso detectado pelos anúncios do roteador e confirmação ao marcar, não bloqueio (o addns não controla o roteador).
- Aparelho com o servidor como gateway mas não marcado: o servidor encaminha com NAT, para "desmarcar" valer na hora.
- Tor, lyrebird e snowflake do Tor Expert Bundle em vez dos pacotes do Debian.

## 10. Deixado para o builder

- Formato exato das tabelas novas no SQLite e das rotas da API.
- Como detectar a interface de rede e montar o broadcast.
- Detalhes visuais da aba, seguindo o visual atual do painel.
