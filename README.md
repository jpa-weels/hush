<p align="center">
  <img src="docs/img/logo.svg" width="96" height="96" alt="">
</p>

<h1 align="center">Hush</h1>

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
  - Já vêm ligadas: AdGuard DNS filter, ph00lt0 Blocklist, HaGeZi Pro, HaGeZi Popupads e HaGeZi Bypass (impede que burlem o DNS).
  - Vêm desligadas: HaGeZi Rastreadores Windows, Amazon e Apple, e HaGeZi NSFW (conteúdo adulto).
  - Dá para adicionar qualquer lista por endereço.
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
- **DNS de saída** comum, HTTPS (DoH) ou TLS (DoT), com reserva se o primeiro cair. O padrão é o Cloudflare com filtro de malware, por DoH.
- **Backup** de tudo em um arquivo, e restauração.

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

Também sem baixar o código. Troque `amd64` por `arm64` num Raspberry Pi ou outro ARM de 64 bits (`uname -m` mostra `aarch64`).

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
