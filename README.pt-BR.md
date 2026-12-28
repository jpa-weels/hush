<p align="center">
  <img src="docs/img/logo.svg" width="96" height="96" alt="">
</p>

<h1 align="center">Hush</h1>

<p align="center"><a href="README.md">English</a> · <strong>Português</strong></p>

<p align="center">Bloqueador de anúncios e rastreadores por DNS para a casa toda, com painel web feito em Rust.</p>

<p align="center">
  <img src="docs/img/painel.png" alt="Dashboard do Hush: consultas, bloqueios, gráfico por hora, domínios mais bloqueados e aparelhos">
</p>

Aponte o DNS do roteador para o computador ou servidor onde o Hush roda. Todos os aparelhos da rede ficam protegidos (celulares, TVs, videogames e computadores) sem instalar nada neles. É um programa só: servidor DNS, painel e métricas juntos. Bloqueio de anuncios no Prime Video, Netflix, Disney+, fica mais facil com o Hush.

- **Windows:** baixe o `Hush.exe` em [Releases](../../releases/latest). Ele fica na bandeja, perto do relógio.
- **Servidor ou NAS:** use a imagem Docker [`jeanweels/hush`](https://hub.docker.com/r/jeanweels/hush), para Intel/AMD e ARM.

## Funções

**Bloqueio**
- **Listas de bloqueio** atualizadas sozinhas todo dia:
  - Já vem ligada: HaGeZi Pro.
  - Prontas para ligar: AdGuard DNS filter, ph00lt0 Blocklist, HaGeZi Popupads, HaGeZi Bypass (impede que burlem o DNS), HaGeZi Rastreadores Windows, Amazon e Apple, e HaGeZi NSFW (conteúdo adulto).
  - Dá para adicionar qualquer lista por endereço.
  - Cada lista mostra quantos sites ela põe em uso. A primeira ligada conta tudo o que tem; cada próxima conta só o que acrescenta.
- **Regras:** bloqueie ou libere um domínio na mão. Uma regra sua sempre vale mais que as listas.
- **Automático:** acha domínios com cara de anúncio e rastreadores disfarçados (CNAME). Opcionalmente, pede uma segunda opinião a uma IA (chave da OpenAI). A chave fica só no servidor.
- **Sites:** digite "youtube" e veja todos os domínios que os aparelhos usaram ao abrir o site, com bloqueio em um clique. Também dá para gravar enquanto você navega.

**Controle por aparelho**
- **Aparelhos:** dê nome a cada aparelho. O nome e as regras seguem o aparelho pelo MAC, mesmo se o IP mudar. Quando o aparelho anuncia o próprio nome na rede, o Hush preenche sozinho.
- **Categorias:** barre redes sociais, vídeo, jogos, compras, apostas, conteúdo adulto e outros com um botão.
- **Perfis e horários:** junte aparelhos num perfil (ex.: "Crianças") e escolha o que fica bloqueado em cada dia e horário.
- **Busca segura** no Google, Bing e YouTube.
- **Anti-burla:** barra DNS por fora, Retransmissão Privada do iCloud e apps de VPN. Firefox e iPhone voltam a usar o DNS da casa.

**Painel**
- **Realtime:** cada consulta na hora, com o motivo de cada bloqueio e filtro por aparelho, domínio ou só bloqueadas.
- **Dashboard:** consultas, bloqueios, gráfico por hora, aparelhos e domínios mais ativos.
- **Uso por aparelho**, histórico guardado por 30 dias (dá para mudar ou limpar).
- **DNS de saída** comum, HTTPS (DoH) ou TLS (DoT), cada consulta vai para o que está respondendo mais rápido (medido a cada minuto), ou para o primeiro da lista, se preferir. Se um cair, o próximo responde na hora. O padrão é o Cloudflare com filtro de malware, por DoH.
- **Backup** de tudo em um arquivo, e restauração.
- **Idioma:** português, inglês ou espanhol, em **Configurações > Geral**. Vale para todo mundo que usa o painel.

**Limite:** o DNS não remove anúncios que vêm do mesmo domínio do conteúdo, como os do YouTube e do Instagram. Para esses, só uma extensão no navegador.

## Instalar

### Windows

1. Baixe o `Hush.exe` em [Releases](../../releases/latest) e coloque numa pasta só dele, por exemplo `C:\Hush`. Os dados ficam na pasta `data`, ao lado do exe.
2. Abra o `Hush.exe`. Aparece um ícone na bandeja e uma janela com o código do primeiro acesso.
3. Clique no ícone e depois em **Mostrar painel**. Use o código para criar usuário e senha.
4. O menu do ícone mostra o IP para colocar como DNS nos aparelhos. O menu também tem **Desativar bloqueio**, **Iniciar com o Windows** e **Redefinir senha do painel**.

A porta 53 precisa estar livre. Se o Windows reclamar, veja se outro programa de DNS está aberto.

### Docker (servidor, NAS, Raspberry Pi)

Não precisa baixar o código. O jeito mais rápido é um comando só:

```sh
docker run -d --name hush --restart always --network host \
  -v hush-data:/var/lib/addns jeanweels/hush:latest
docker logs hush 2>&1 | grep Código
```

Ou com Docker Compose. Crie uma pasta, salve o conteúdo abaixo como `docker-compose.yml` dentro dela e rode os comandos na mesma pasta:

```yaml
services:
  addns:
    image: jeanweels/hush:latest
    restart: always
    network_mode: host
    volumes:
      - addns-data:/var/lib/addns

volumes:
  addns-data:
```

```sh
docker compose up -d
docker compose logs addns | grep Código
```

No Synology, cole esse mesmo conteúdo num projeto do Container Manager.

Abra `http://IP-DO-SERVIDOR:3000` e use o código do log para criar usuário e senha.

- **A rede host é obrigatória.** Sem ela, o Docker troca o IP dos aparelhos pelo IP interno dele e todos aparecem como um aparelho só.
- **Para atualizar:** `docker compose pull && docker compose up -d` (ou baixe a imagem de novo e recrie o container). Os dados ficam no volume, e o banco se atualiza sozinho.
- **Portas:** 53 (UDP e TCP) para o DNS, 3000 para o painel. Para mudar, monte um `config.toml` em `/etc/addns/config.toml` (modelo em [deploy/config.example.toml](deploy/config.example.toml)).

### Linux direto (systemd)

Também sem baixar o código. Troque `amd64` por `arm64` num Raspberry Pi ou outro ARM de 64 bits (`uname -m` mostra `aarch64`). Para o Raspberry Pi há um [passo a passo completo](#raspberry-pi-passo-a-passo).

```sh
curl -fL -o addns https://github.com/jpa-weels/hush/releases/latest/download/hush-linux-amd64
sudo install -m 755 addns /usr/local/bin/addns
sudo useradd --system --home /var/lib/addns --shell /usr/sbin/nologin addns
sudo install -d -o addns -g addns /var/lib/addns /etc/addns
sudo curl -fL -o /etc/addns/config.toml https://raw.githubusercontent.com/jpa-weels/hush/main/deploy/config.example.toml
sudo curl -fL -o /etc/systemd/system/addns.service https://raw.githubusercontent.com/jpa-weels/hush/main/deploy/addns.service
sudo systemctl daemon-reload && sudo systemctl enable --now addns
journalctl -u addns | grep Código
```

Se o sistema já usa a porta 53 (systemd-resolved), desligue o stub antes. Em `/etc/systemd/resolved.conf`, ponha `DNSStubListener=no` e rode `sudo systemctl restart systemd-resolved`.

### Raspberry Pi (passo a passo)

O Hush roda direto no Raspberry, sem Docker. Ele fica ligado o tempo todo e gasta pouca energia.

**O que você precisa**

- Um Raspberry Pi 3, 4 ou 5. O Zero 2 W também deve servir, mas tem pouca memória.
- Um cartão microSD de 8 GB ou mais, de boa marca.
- A fonte do Raspberry.
- Cabo de rede até o roteador. Wi-Fi funciona, mas o cabo é mais estável.

**1. Gravar o sistema**

1. No seu computador, instale o [Raspberry Pi Imager](https://www.raspberrypi.com/software/).
2. Escolha o seu modelo e, em sistema, **Raspberry Pi OS Lite (64-bit)**. Tem que ser o de 64 bits.
3. Quando ele perguntar se quer editar as configurações, clique em **Editar** e preencha:
   - nome do aparelho: `hush`;
   - usuário e senha;
   - Wi-Fi, só se não for usar cabo;
   - na aba **Serviços**, ative o **SSH** com senha.
4. Grave, coloque o cartão no Raspberry e ligue. A primeira partida leva uns 2 minutos.

**2. Entrar no Raspberry**

No terminal do seu computador (no Windows, o PowerShell serve):

```sh
ssh seu-usuario@hush.local
```

Se `hush.local` não for encontrado, veja o IP do Raspberry na lista de aparelhos do roteador e use `ssh seu-usuario@IP`.

**3. Fixar o IP**

O DNS da rede não pode mudar de endereço. No roteador, procure **Reserva de DHCP** (ou "IP fixo") e reserve o IP atual do Raspberry. Daqui para frente, chamamos esse endereço de `IP-DO-PI`.

**4. Instalar o Hush**

Ainda no SSH, confira que o sistema é de 64 bits. Este comando tem que mostrar `aarch64`:

```sh
uname -m
```

Depois, rode os comandos abaixo, um bloco de cada vez:

```sh
curl -fL -o addns https://github.com/jpa-weels/hush/releases/latest/download/hush-linux-arm64
sudo install -m 755 addns /usr/local/bin/addns
sudo useradd --system --home /var/lib/addns --shell /usr/sbin/nologin addns
sudo install -d -o addns -g addns /var/lib/addns /etc/addns
sudo curl -fL -o /etc/addns/config.toml https://raw.githubusercontent.com/jpa-weels/hush/main/deploy/config.example.toml
sudo curl -fL -o /etc/systemd/system/addns.service https://raw.githubusercontent.com/jpa-weels/hush/main/deploy/addns.service
```

```sh
sudo systemctl daemon-reload
sudo systemctl enable --now addns
```

O Hush já está rodando e volta sozinho sempre que o Raspberry ligar.

**5. Abrir o painel**

Pegue o código de primeiro acesso:

```sh
journalctl -u addns | grep Código
```

No navegador, abra `http://IP-DO-PI:3000`, digite o código e crie o usuário e a senha do painel.

**6. Apontar a rede para o Hush**

Siga [Configurar o roteador](#configurar-o-roteador) usando o `IP-DO-PI` como DNS.

**Para atualizar**

```sh
curl -fL -o addns https://github.com/jpa-weels/hush/releases/latest/download/hush-linux-arm64
sudo install -m 755 addns /usr/local/bin/addns
sudo systemctl restart addns
```

Os dados ficam em `/var/lib/addns`, e o banco se atualiza sozinho. Antes de atualizar, vale fazer um backup em **Configurações > Backup**.

**Se algo der errado**

- Ver se está rodando: `systemctl status addns`
- Ver os últimos avisos: `journalctl -u addns -n 50`
- "Endereço já em uso" na porta 53: outro programa de DNS está usando a porta. O Raspberry Pi OS não traz nenhum, mas se você instalou o Pi-hole, por exemplo, desligue-o antes.

## Configurar o roteador

1. No roteador, em DHCP ou DNS da rede local, coloque o IP do Hush como DNS.
2. Não coloque um DNS público como secundário. Se colocar, parte das consultas passa sem bloqueio.
3. A página **Ajuda** do painel explica IPv6 e aparelhos com "DNS privado".

## Gerar os programas

Para isso, sim, baixe o código:

```sh
git clone https://github.com/jpa-weels/hush.git
cd hush
```

Os scripts rodam no Git Bash (Windows), Linux ou Mac e compilam dentro do Docker. Só é preciso ter o Docker e o Node.js.

| O quê | Comando | Saída |
|---|---|---|
| Windows (64 bits) | `./scripts/build-windows.sh` | `target-win/Hush.exe` |
| Linux Intel/AMD e ARM | `./scripts/build-linux.sh` | `target-linux/hush-linux-amd64` e `hush-linux-arm64` |
| Linux só ARM | `PLATFORMS=linux/arm64 ./scripts/build-linux.sh` | `target-linux/hush-linux-arm64` |
| Imagem Docker, só no seu PC | `./scripts/publish-docker.sh --sem-enviar` | imagem `jeanweels/hush` local |

Num PC Intel/AMD, o ARM é compilado emulado e demora bem mais, de 30 minutos a mais de uma hora.

### Mac

Ainda não testado. Precisa do Rust ([rustup.rs](https://rustup.rs)), do Node.js e das ferramentas do Xcode (`xcode-select --install`).

```sh
(cd web && npm ci && npm run build)
cargo build --release -p addns
sudo ./target/release/addns --config deploy/config.example.toml
```

O `sudo` é para usar a porta 53. Funciona em Mac Intel e Apple Silicon. No Mac, o vínculo de aparelhos pelo MAC não funciona, e os aparelhos ficam pelo IP.

### Sem Docker (Linux)

```sh
(cd web && npm ci && npm run build)
cargo build --release -p addns
```

O binário fica em `target/release/addns`.

## Versões e publicação

A versão fica em `Cargo.toml`, em `[workspace.package] version`. Ela vira a tag do Git (`v0.1.0`).

Para lançar uma versão nova:

1. Suba a versão em `Cargo.toml` e faça o commit.
2. Gere os programas:
   ```sh
   ./scripts/build-windows.sh
   ./scripts/build-linux.sh        # opcional
   ```
3. Crie a tag e a Release no GitHub com o `Hush.exe` (e os binários Linux, se gerados):
   ```sh
   gh auth login                   # uma vez
   ./scripts/release.sh
   ```

O `release.sh` recusa publicar se houver mudança sem commit, se faltar o `Hush.exe` ou se a tag já existir.

## Desenvolvimento

- **Motor de bloqueio:** `crates/core` (Rust puro, sem rede).
- **Servidor:** `crates/server` (DNS, API, SQLite, painel embutido). O nome interno é `addns`.
- **Painel:** `web/` (Vite + React). `npm run dev` em `web/` usa a API em `localhost:3000`.
- **Testes:** `cargo test --workspace`. No Windows sem compilador C, use `./scripts/cargo-linux.sh test --workspace`, que roda dentro do Docker.

## Licença

MIT. Veja o arquivo [LICENSE](LICENSE).
