# addns

Bloqueador de anúncios por DNS, com painel web. Um executável só: servidor DNS, painel e métricas juntos.

- Listas de bloqueio por endereço, atualizadas sozinhas todo dia. Já vêm ligadas: AdGuard DNS filter, HaGeZi Pro, HaGeZi Blocklist (ph00lt0), HaGeZi Popupads e HaGeZi Bypass, que impede burlar o DNS. Vêm desligadas: os rastreadores do Windows, da Amazon e da Apple, e a NSFW (conteúdo adulto).
- Bloquear ou liberar domínios na mão, pelo Log ou pela página **Sites**.
- **Sites**: digite "youtube" e veja todos os domínios que o aparelho usou ao abrir o site, com bloqueio em um clique. Também dá para **gravar** enquanto você navega.
- Detecção automática de domínios com cara de anúncio e de rastreadores disfarçados (CNAME).
- DNS de saída à sua escolha: comum, HTTPS (DoH) ou TLS (DoT), com reserva se o primeiro cair.

O DNS não remove anúncios que vêm do mesmo domínio do conteúdo (YouTube, Instagram). Para isso só extensão no navegador.

## Instalar com Docker (recomendado)

```sh
docker compose -f deploy/docker-compose.yml up -d --build
docker compose -f deploy/docker-compose.yml logs addns | grep Código
```

Abra `http://IP-DO-SERVIDOR:3000`, use o código que apareceu no log e crie usuário e senha.

### Testar no Windows ou Mac (Docker Desktop)

No Docker Desktop a rede host fica presa na máquina virtual dele, então o painel não abre nem em `localhost`. Para testar, use o compose com portas mapeadas:

```sh
docker compose -f deploy/docker-compose.windows.yml up -d --build
```

Painel em `http://localhost:3000`, DNS na porta 5300. Todos os aparelhos aparecem com o IP interno do Docker, então isso serve só para teste.

## Instalar direto no Linux (systemd)

```sh
# no diretório do projeto
(cd web && npm ci && npm run build)
cargo build --release -p addns
sudo install -m 755 target/release/addns /usr/local/bin/addns
sudo useradd --system --home /var/lib/addns --shell /usr/sbin/nologin addns
sudo install -d -o addns -g addns /var/lib/addns /etc/addns
sudo cp config.example.toml /etc/addns/config.toml
sudo cp deploy/addns.service /etc/systemd/system/
sudo systemctl daemon-reload && sudo systemctl enable --now addns
journalctl -u addns | grep Código
```

Se o sistema já usa a porta 53 (systemd-resolved), desligue o stub antes: em `/etc/systemd/resolved.conf` ponha `DNSStubListener=no` e rode `sudo systemctl restart systemd-resolved`.

## Configurar o roteador

1. No roteador, em DHCP ou DNS da rede local, coloque o IP deste servidor como DNS.
2. Não coloque um DNS público como secundário, senão parte das consultas passa sem bloqueio.
3. Veja a página **Ajuda** no painel para IPv6 e aparelhos com "DNS privado".

## Configuração

`config.toml` só tem o mínimo para subir (veja `config.example.toml`): portas do DNS e do painel e a pasta de dados. O resto se ajusta no painel.

## Desenvolvimento

- Motor de bloqueio: `crates/core` (Rust puro, sem rede).
- Servidor: `crates/server` (DNS, API, SQLite, painel embutido).
- Painel: `web/` (Vite + React). `npm run dev` em `web/` usa a API em `localhost:3000`.
- Testes: `cargo test --workspace`. Nesta máquina Windows, sem compilador C, use `scripts/cargo-linux.sh test --workspace` (roda dentro do Docker).
