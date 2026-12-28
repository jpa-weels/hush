<p align="center">
  <img src="docs/img/logo.svg" width="96" height="96" alt="">
</p>

<h1 align="center">Hush</h1>

<p align="center"><strong>English</strong> · <a href="README.pt-BR.md">Português</a></p>

<p align="center">A DNS ad and tracker blocker for the whole home, with a web panel, written in Rust.</p>

<p align="center">
  <img src="docs/img/painel.png" alt="Hush dashboard: queries, blocks, hourly chart, most blocked domains and devices">
</p>

Point your router's DNS to the computer or server where Hush runs. Every device on the network is protected (phones, TVs, game consoles and computers) without installing anything on them. It is a single program: DNS server, panel and metrics together. Blocking ads on Prime Video, Netflix and Disney+ gets easier with Hush.

- **Windows:** download `Hush.exe` from [Releases](../../releases/latest). It lives in the tray, next to the clock.
- **Server or NAS:** use the Docker image [`jeanweels/hush`](https://hub.docker.com/r/jeanweels/hush), for Intel/AMD and ARM.

The panel speaks English, Portuguese and Spanish.

## Features

**Blocking**
- **Block lists** that update themselves every day:
  - On by default: HaGeZi Pro.
  - Ready to turn on: AdGuard DNS filter, ph00lt0 Blocklist, HaGeZi Popupads, HaGeZi Bypass (stops devices from getting around the DNS), HaGeZi trackers for Windows, Amazon and Apple, and HaGeZi NSFW (adult content).
  - You can add any list by its address.
  - Each list shows how many sites it puts in use. The first list turned on counts everything it has; each next one counts only what it adds.
- **Rules:** block or allow a domain by hand. Your rule always wins over the lists.
- **Automatic:** finds domains that look like ads, and trackers in disguise (CNAME). Optionally, it asks an AI for a second opinion (OpenAI key). The key stays on the server.
- **Sites:** type "youtube" and see every domain the devices used when opening the site, with one-click blocking. You can also record while you browse.

**Per-device control**
- **Devices:** name each device. The name and the rules follow the device by its MAC, even if the IP changes. When a device announces its own name on the network, Hush fills it in.
- **Categories:** block social networks, video, games, shopping, betting, adult content and more with one switch.
- **Profiles and schedules:** group devices in a profile (e.g. "Kids") and choose what stays blocked on each day and at each hour.
- **Safe search** on Google, Bing and YouTube.
- **Anti-bypass:** blocks outside DNS, iCloud Private Relay and VPN apps. Firefox and iPhone go back to using the home DNS.

**Panel**
- **Realtime:** every query as it happens, with the reason for each block and filters by device, domain or blocked only.
- **Dashboard:** queries, blocks, hourly chart, most active devices and domains.
- **Usage by device**, history kept for 30 days (you can change or clear it).
- **Upstream DNS** plain, HTTPS (DoH) or TLS (DoT), each query goes to the one answering fastest (measured every minute), or to the first on the list if you prefer. If one goes down, the next answers right away. The default is Cloudflare with malware filtering, over DoH.
- **Backup** of everything in one file, and restore.
- **Language:** English, Portuguese or Spanish, in **Settings > General**. It applies to everyone who uses the panel.

**Limit:** DNS cannot remove ads that come from the same domain as the content, like the ones on YouTube and Instagram. For those you need a browser extension.

## Install

### Windows

1. Download `Hush.exe` from [Releases](../../releases/latest) and put it in a folder of its own, for example `C:\Hush`. The data stays in the `data` folder, next to the exe.
2. Open `Hush.exe`. An icon shows up in the tray, plus a window with the first access code.
3. Click the icon and then **Show panel**. Use the code to create a username and password.
4. The icon menu shows the IP to set as DNS on the devices. The menu also has **Turn blocking off**, **Start with Windows** and **Reset panel password**.

Port 53 must be free. If Windows complains, check whether another DNS program is open.

### Docker (server, NAS, Raspberry Pi)

No need to download the code. The fastest way is a single command:

```sh
docker run -d --name hush --restart always --network host \
  -v hush-data:/var/lib/addns jeanweels/hush:latest
docker logs hush 2>&1 | grep Code
```

Or with Docker Compose. Create a folder, save the content below as `docker-compose.yml` inside it and run the commands in the same folder:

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
docker compose logs addns | grep Code
```

On Synology, paste the same content into a Container Manager project.

Open `http://SERVER-IP:3000` and use the code from the log to create a username and password.

- **Host networking is required.** Without it, Docker swaps the devices' IPs for its own internal IP and they all show up as a single device.
- **To update:** `docker compose pull && docker compose up -d` (or pull the image again and recreate the container). The data stays in the volume, and the database updates itself.
- **Ports:** 53 (UDP and TCP) for DNS, 3000 for the panel. To change them, mount a `config.toml` at `/etc/addns/config.toml` (template in [deploy/config.example.toml](deploy/config.example.toml)).

### Linux directly (systemd)

Also without downloading the code. Replace `amd64` with `arm64` on a Raspberry Pi or another 64-bit ARM (`uname -m` shows `aarch64`). For the Raspberry Pi there is a [full step by step](#raspberry-pi-step-by-step).

```sh
curl -fL -o addns https://github.com/jpa-weels/hush/releases/latest/download/hush-linux-amd64
sudo install -m 755 addns /usr/local/bin/addns
sudo useradd --system --home /var/lib/addns --shell /usr/sbin/nologin addns
sudo install -d -o addns -g addns /var/lib/addns /etc/addns
sudo curl -fL -o /etc/addns/config.toml https://raw.githubusercontent.com/jpa-weels/hush/main/deploy/config.example.toml
sudo curl -fL -o /etc/systemd/system/addns.service https://raw.githubusercontent.com/jpa-weels/hush/main/deploy/addns.service
sudo systemctl daemon-reload && sudo systemctl enable --now addns
journalctl -u addns | grep Code
```

If the system already uses port 53 (systemd-resolved), turn off its stub first. In `/etc/systemd/resolved.conf`, set `DNSStubListener=no` and run `sudo systemctl restart systemd-resolved`.

### Raspberry Pi (step by step)

Hush runs directly on the Raspberry, without Docker. It stays on all the time and uses little power.

**What you need**

- A Raspberry Pi 3, 4 or 5. The Zero 2 W should also work, but it has little memory.
- A microSD card of 8 GB or more, from a good brand.
- The Raspberry's power supply.
- A network cable to the router. Wi-Fi works, but the cable is more stable.

**1. Write the system**

1. On your computer, install [Raspberry Pi Imager](https://www.raspberrypi.com/software/).
2. Choose your model and, as the system, **Raspberry Pi OS Lite (64-bit)**. It has to be the 64-bit one.
3. When it asks whether you want to edit the settings, click **Edit** and fill in:
   - hostname: `hush`;
   - username and password;
   - Wi-Fi, only if you will not use a cable;
   - on the **Services** tab, turn on **SSH** with a password.
4. Write it, put the card in the Raspberry and turn it on. The first boot takes about 2 minutes.

**2. Log in to the Raspberry**

In your computer's terminal (on Windows, PowerShell works):

```sh
ssh your-user@hush.local
```

If `hush.local` is not found, look up the Raspberry's IP in the router's device list and use `ssh your-user@IP`.

**3. Fix the IP**

The network's DNS cannot change address. On the router, look for **DHCP reservation** (or "static IP") and reserve the Raspberry's current IP. From here on, we call that address `PI-IP`.

**4. Install Hush**

Still over SSH, check that the system is 64-bit. This command must show `aarch64`:

```sh
uname -m
```

Then run the commands below, one block at a time:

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

Hush is now running and starts again by itself whenever the Raspberry turns on.

**5. Open the panel**

Get the first access code:

```sh
journalctl -u addns | grep Code
```

In the browser, open `http://PI-IP:3000`, type the code and create the panel's username and password. The first access screen lets you pick the language.

**6. Point the network to Hush**

Follow [Router setup](#router-setup) using `PI-IP` as the DNS.

**To update**

```sh
curl -fL -o addns https://github.com/jpa-weels/hush/releases/latest/download/hush-linux-arm64
sudo install -m 755 addns /usr/local/bin/addns
sudo systemctl restart addns
```

The data stays in `/var/lib/addns`, and the database updates itself. Before updating, it is worth making a backup in **Settings > Backup**.

**If something goes wrong**

- Check that it is running: `systemctl status addns`
- See the latest messages: `journalctl -u addns -n 50`
- "Address already in use" on port 53: another DNS program is using the port. Raspberry Pi OS ships none, but if you installed Pi-hole, for example, turn it off first.

## Router setup

1. On the router, under DHCP or local network DNS, set Hush's IP as the DNS.
2. Do not set a public DNS as secondary. If you do, part of the queries get through unblocked.
3. The panel's **Help** page explains IPv6 and devices with "private DNS".

## Building

For this, yes, download the code:

```sh
git clone https://github.com/jpa-weels/hush.git
cd hush
```

The scripts run in Git Bash (Windows), Linux or Mac and compile inside Docker. You only need Docker and Node.js.

| What | Command | Output |
|---|---|---|
| Windows (64-bit) | `./scripts/build-windows.sh` | `target-win/Hush.exe` |
| Linux Intel/AMD and ARM | `./scripts/build-linux.sh` | `target-linux/hush-linux-amd64` and `hush-linux-arm64` |
| Linux ARM only | `PLATFORMS=linux/arm64 ./scripts/build-linux.sh` | `target-linux/hush-linux-arm64` |
| Docker image, on your PC only | `./scripts/publish-docker.sh --sem-enviar` | local `jeanweels/hush` image |

On an Intel/AMD PC, ARM is compiled under emulation and takes much longer, from 30 minutes to over an hour.

### Mac

Not tested yet. You need Rust ([rustup.rs](https://rustup.rs)), Node.js and the Xcode tools (`xcode-select --install`).

```sh
(cd web && npm ci && npm run build)
cargo build --release -p addns
sudo ./target/release/addns --config deploy/config.example.toml
```

The `sudo` is for using port 53. It works on Intel Macs and Apple Silicon. On Mac, linking devices by MAC does not work, and devices are tracked by IP.

### Without Docker (Linux)

```sh
(cd web && npm ci && npm run build)
cargo build --release -p addns
```

The binary ends up in `target/release/addns`.

## Versions and releases

The version lives in `Cargo.toml`, under `[workspace.package] version`. It becomes the Git tag (`v0.1.0`).

To release a new version:

1. Bump the version in `Cargo.toml` and commit.
2. Build the programs:
   ```sh
   ./scripts/build-windows.sh
   ./scripts/build-linux.sh        # optional
   ```
3. Create the tag and the GitHub Release with `Hush.exe` (and the Linux binaries, if built):
   ```sh
   gh auth login                   # once
   ./scripts/release.sh
   ```

`release.sh` refuses to publish if there are uncommitted changes, if `Hush.exe` is missing or if the tag already exists.

## Development

- **Blocking engine:** `crates/core` (pure Rust, no network).
- **Server:** `crates/server` (DNS, API, SQLite, embedded panel). The internal name is `addns`.
- **Panel:** `web/` (Vite + React). `npm run dev` in `web/` uses the API at `localhost:3000`. Every text is written in the three languages side by side: `t('Salvar', 'Save', 'Guardar')`.
- **Tests:** `cargo test --workspace`. On Windows without a C compiler, use `./scripts/cargo-linux.sh test --workspace`, which runs inside Docker.

## License

MIT. See [LICENSE](LICENSE).
