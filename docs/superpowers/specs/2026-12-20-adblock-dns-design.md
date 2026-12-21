# Bloqueador de anúncios por DNS em Rust, com painel web — Design

Data: 2026-12-20
Status: rascunho para aprovação

## 1. Intenção

Um "AdGuard Home próprio" escrito em Rust. Os aparelhos da casa (ou um PC só)
usam o programa como servidor DNS. Ele bloqueia domínios de anúncio e
rastreamento usando listas cadastradas pelo usuário, regras manuais e uma
detecção automática. As consultas liberadas são repassadas para um DNS de
saída escolhido no painel (Cloudflare, Quad9, Google etc., inclusive
criptografado).

Tudo é controlado por um painel web com métricas. A função que mais diferencia
o projeto: o usuário abre um site (ex.: YouTube) e o painel mostra todos os
domínios que o aparelho usou ao abrir aquele site, com um clique para
bloquear cada um.

## 2. Objetivos

1. Servidor DNS (UDP e TCP) que bloqueia por listas, regras manuais e detecção automática.
2. Listas de bloqueio adicionadas por URL no painel, com atualização automática.
3. Domínios adicionados manualmente para bloquear ou liberar.
4. Escolha, no painel, do DNS de saída (UDP comum, DNS-over-HTTPS, DNS-over-TLS).
5. Detecção automática de domínios de anúncio, com motivo visível e reversível.
6. Página "Sites": domínios usados ao abrir um site, com botão de bloqueio.
7. Dashboard com métricas.
8. Um executável só, rodando em Windows, Linux e Docker.

## 3. Não objetivos (por enquanto)

- **ESP32**: adiado pelo usuário. O motor de bloqueio fica num crate separado,
  sem dependência de rede/tokio, para facilitar uma versão futura.
- **Remover anúncios do YouTube/Instagram**: impossível por DNS (anúncio vem do
  mesmo domínio do conteúdo). O painel deve deixar isso claro, não prometer.
- Interceptar HTTPS, extensão de navegador, servidor DHCP.
- Vários usuários/permissões no painel (um usuário administrador só).
- Regras cosméticas das listas (`##`, `#@#`): ignoradas, DNS não usa.

## 4. Anti-objetivos (seria fracasso mesmo funcionando)

- **Quebrar a internet em silêncio.** Todo bloqueio precisa aparecer no log com
  o motivo (qual lista, regra manual ou "automático") e ter botão "liberar".
- **DNS lento.** Resposta bloqueada ou em cache deve sair em menos de 1 ms no
  servidor; o repasse não pode adicionar atraso perceptível além do upstream.
- **Se o upstream cair, a casa fica sem internet.** Precisa de reserva (fallback).
- Usar nome, marca ou visual do AdGuard.

## 5. Restrições

- Linguagem: Rust (pedido do usuário).
- Painel feito com o skill `motionsites-web-builder` (pedido do usuário),
  adaptado de landing page para dashboard.
- Texto do painel em português brasileiro, frases curtas, sem jargão, sem
  travessão em texto corrido (preferência registrada do usuário).
- Porta 53: no Linux exige root ou `CAP_NET_BIND_SERVICE`; no Windows pode
  conflitar com outro serviço na porta (ICS, Docker). O programa deve dar
  mensagem clara quando não conseguir abrir a porta.

## 6. Abordagens consideradas

| | Descrição | Trocas |
|---|---|---|
| **A (escolhida)** | Um executável Rust com DNS + API + painel embutido (arquivos estáticos do frontend dentro do binário). SQLite para log e métricas. | Instalação trivial (copiar e rodar). Mudar o painel exige recompilar, mas no desenvolvimento o frontend roda à parte com recarga. |
| B | Rust só com DNS + API; painel servido separado (Node/Nginx). | Painel independente, mas dois processos para instalar e manter. |
| Descartada | Log só em memória ou em arquivo texto. | Não sustenta gráficos por hora/dia e busca por site. |

Escolhida pelo usuário: **A**.

## 7. O que foi decidido (pelo usuário)

- Abordagem A.
- Painel com métricas; adicionar listas por URL; adicionar domínios manualmente;
  escolher o DNS de saída; detecção automática que bloqueia.
- Página de "sites" com subdomínios usados e bloqueio em um clique.
- ESP32 fora do escopo agora.

## 8. Design

### 8.1 Estrutura

Workspace Cargo:

- `crates/core`: motor de bloqueio. Parser de listas, estrutura de busca de
  domínios, regras manuais, detecção automática. Sem I/O de rede, sem tokio.
- `crates/server`: binário. DNS (hickory-dns), cache, upstreams, API (axum),
  SQLite (rusqlite ou sqlx), agendador de atualização de listas, painel embutido
  (rust-embed).
- `web/`: frontend gerado com o motionsites-web-builder; `web/dist` é embutido
  no binário no build.

### 8.2 Fluxo de uma consulta

1. Chega consulta (UDP/TCP 53) do aparelho X para `dominio`.
2. Ordem de decisão:
   1. Regra manual de **liberar** → libera (vence tudo).
   2. Regra manual de **bloquear** → bloqueia.
   3. Exceção de lista (`@@||dominio^`) → libera.
   4. Lista de bloqueio → bloqueia.
   5. Detecção automática (8.5) → bloqueia ou só marca, conforme configuração.
   6. Senão → cache → upstream.
3. Na resposta do upstream, checar a cadeia de CNAMEs: se algum alvo estiver
   bloqueado, bloquear a consulta original ("CNAME disfarçado").
4. Toda regra de domínio vale também para os subdomínios
   (`ads.exemplo.com` bloqueia `x.ads.exemplo.com`).
5. Registrar no log: hora, IP do aparelho, domínio, tipo (A/AAAA/…), decisão,
   motivo (lista X / manual / automático / CNAME), upstream usado, tempo.

Resposta de bloqueio: padrão `0.0.0.0` / `::` (responde rápido, apps não ficam
tentando). Opção no painel para NXDOMAIN.

### 8.3 Listas

- Adicionar por URL e nome; ativar/desativar; remover; botão "atualizar agora".
- Atualização automática a cada 24 h (configurável). Cópia salva em disco para
  funcionar sem internet no boot.
- Formatos aceitos: arquivo hosts (`0.0.0.0 dominio`), um domínio por linha,
  sintaxe adblock no subconjunto que serve para DNS (`||dominio^`,
  `@@||dominio^`, comentários `!` e `#`). O resto é ignorado e contado como
  "linhas ignoradas".
- Painel mostra por lista: nº de regras, última atualização, erro se falhou.
- Listas sugeridas pré-cadastradas (desativadas ou ativadas, decisão do
  builder): AdGuard DNS filter, OISD, StevenBlack hosts.

Nota: na conversa foi citado o `adblock-rust` (Brave). Ele é feito para
bloquear URLs no navegador; para DNS só precisamos do domínio, então um parser
próprio do subconjunto acima é mais simples e leve. Fica a critério do builder
usar o crate se for vantajoso.

### 8.4 DNS de saída

- Lista ordenada de servidores, cada um com tipo (UDP, DoH, DoT) e endereço.
  Presets em um clique: Cloudflare, Quad9, Google, AdGuard DNS público.
- Estratégia: usar o primeiro; se falhar ou passar do tempo limite, tentar o
  próximo (fallback). Botão "testar" mostra a latência de cada um.
- Cache respeitando TTL, com tamanho máximo configurável.

### 8.5 Detecção automática

Cada domínio que passaria pelas listas sem bloqueio recebe uma pontuação:

- **Padrões no nome** (rótulos como `ads`, `adserver`, `adservice`, `track`,
  `tracking`, `telemetry`, `analytics`, `metrics`, `pixel`, `beacon`, `stats`):
  conta mais quando o padrão é um rótulo inteiro, não parte de uma palavra.
- **Vizinhança**: muitos subdomínios do mesmo domínio raiz (eTLD+1, via Public
  Suffix List) já estão bloqueados por lista.
- **CNAME disfarçado** (8.2 passo 3): sempre bloqueia, não depende de pontuação.

Configuração: desligado / só marcar / bloquear acima do limite. Padrão:
**bloquear**, com limite conservador. Domínios bloqueados automaticamente
aparecem com etiqueta "automático" no log e numa lista própria, com "liberar"
(que cria regra manual de liberar).

### 8.6 Página "Sites" (domínios usados por um site)

O DNS não sabe qual site foi aberto; ele correlaciona pelo tempo e pelo aparelho.

- **Pelo histórico**: o usuário digita/escolhe um site (ex.: `youtube`) e um
  aparelho (ou todos) e um período. Para cada vez que o aparelho consultou o
  site, o sistema junta os domínios que o mesmo aparelho consultou numa janela
  de tempo em volta (padrão 30 s, configurável). Resultado: lista de domínios
  com nº de consultas, status atual (liberado / bloqueado por lista / manual /
  automático), etiqueta "anúncio conhecido" quando bater em lista, e botões
  "bloquear" e "liberar". Opção de bloquear o domínio exato ou o domínio raiz.
- **Ao vivo ("gravar")**: o usuário escolhe um aparelho, clica em gravar, abre o
  site, clica em parar. Mostra tudo que o aparelho consultou nesse intervalo,
  com os mesmos botões.
- Aviso fixo na página: bloquear domínios de conteúdo (ex.: `googlevideo.com`)
  quebra o site; anúncios do YouTube não são removíveis por DNS.

### 8.7 Dashboard (métricas)

- Cartões: consultas hoje, bloqueadas (nº e %), bloqueadas automaticamente,
  latência média do upstream, taxa de acerto do cache, total de regras ativas.
- Gráfico de consultas e bloqueios por hora (24 h) e por dia (7 e 30 dias).
- Top domínios consultados, top bloqueados, top aparelhos.
- Log de consultas ao vivo com filtro (aparelho, domínio, só bloqueados) e
  botões bloquear/liberar em cada linha.

### 8.8 Aparelhos

Identificados por IP. O painel permite dar nome a um IP ("Celular Jean").
Nomes usados no log, no dashboard e na página Sites.

### 8.9 Armazenamento e configuração

- `config.toml` só com o mínimo para subir: portas (DNS 53, painel 3000),
  endereço de escuta, pasta de dados.
- SQLite na pasta de dados: listas, regras manuais, upstreams, aparelhos,
  configurações do painel, log de consultas, agregados por hora.
- Retenção do log: 30 dias (configurável). Agregados horários guardados mais
  tempo para os gráficos.
- Escrita do log em lote (não uma transação por consulta) para não atrasar o DNS.

### 8.10 Painel e API

- API REST JSON em `/api/...`; log ao vivo e modo "gravar" via SSE ou WebSocket.
- Login com usuário e senha definidos no primeiro acesso (senha com hash
  argon2), sessão por cookie. Sem login o painel não abre.
- Páginas: Dashboard, Log, Sites, Listas, Regras (bloquear/liberar manual),
  Automático, DNS de saída, Aparelhos, Configurações.
- Visual: gerado com o motionsites-web-builder; tema escuro como padrão
  (decisão do builder confirmar com o usuário ao ver o primeiro mockup).

### 8.11 Implantação e rede (decidido pelo usuário)

- Roda num **servidor sempre ligado**. O roteador entrega o IP desse servidor
  como DNS para todos os aparelhos via DHCP. Assim cada aparelho consulta
  direto e o IP de origem identifica o aparelho.
- Rodar como serviço com reinício automático: unit systemd no Linux, serviço do
  Windows no Windows. Em Docker, usar **rede host** (`network_mode: host`), senão
  o NAT esconde o IP dos aparelhos e quebra Sites/Aparelhos.
- Escutar em todas as interfaces por padrão (IPv4 e IPv6), configurável.
- **Só a rede local:** o DNS responde apenas a IPs privados (RFC 1918, loopback,
  link-local, ULA IPv6); lista de faixas permitidas editável. Evita servidor
  aberto usado em ataque de amplificação. Limite de consultas por IP.
- Painel em HTTP na rede local. Primeiro acesso: a senha do administrador só
  pode ser criada com um código de uso único impresso no terminal/log ao subir.
- Página de ajuda no painel: como configurar o roteador; não colocar um DNS
  público como secundário no DHCP (vaza consultas sem bloqueio); roteadores que
  anunciam o próprio DNS IPv6 deixam aparelhos escaparem; como desligar "DNS
  privado" no Android e "DNS seguro" em navegadores.

## 9. Chamadas minhas (não confirmadas pelo usuário)

- Resposta de bloqueio `0.0.0.0`/`::` como padrão.
- Login obrigatório no painel, criado com código de uso único do terminal.
- DNS só aceita IPs da rede local; painel sem HTTPS (só LAN).
- Retenção de 30 dias; janela de 30 s na página Sites.
- Detecção automática no modo "bloquear" por padrão (o usuário pediu que
  reconheça e bloqueie). A checagem de CNAME compara só com listas e regras
  manuais, não com domínios detectados automaticamente.
- Aparelhos com DNS criptografado próprio: só ajuda no painel; aceitar DoH/DoT
  vindo dos aparelhos fica para depois.
- `crates/core` em Rust normal (std), apenas sem rede/tokio; nada de `no_std`
  agora. Adaptar para ESP32 (inclusive regra reduzida) é trabalho futuro.
- Parser próprio em vez de `adblock-rust`.
- Nome do binário/projeto: provisório `addns` até o usuário escolher.

## 10. Deixado para o builder

- Estrutura de dados da busca de domínios (hash set de sufixos, trie etc.),
  desde que suporte ~1–2 milhões de regras com pouca memória.
- Pesos exatos da pontuação automática e o limite.
- Biblioteca SQLite (rusqlite vs sqlx), formato exato da API.
- Stack do frontend, conforme o que o motionsites-web-builder gerar.
- Empacotamento (Dockerfile, serviço Windows/systemd).
