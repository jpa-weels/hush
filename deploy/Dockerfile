# Build: docker build -f deploy/Dockerfile -t addns .
FROM node:22-bookworm-slim AS web
WORKDIR /src/web
COPY web/package.json web/package-lock.json ./
RUN npm ci
COPY web/ ./
RUN npm run build

FROM rust:1-bookworm AS build
WORKDIR /src
COPY Cargo.toml Cargo.lock ./
COPY crates ./crates
COPY --from=web /src/web/dist ./web/dist
RUN cargo build --release -p addns

# Só o binário, para scripts/build-linux.sh (docker buildx build --target bin -o ...).
FROM scratch AS bin
COPY --from=build /src/target/release/addns /hush

FROM debian:bookworm-slim
RUN apt-get update && apt-get install -y --no-install-recommends ca-certificates && rm -rf /var/lib/apt/lists/*
COPY --from=build /src/target/release/addns /usr/local/bin/addns
WORKDIR /var/lib/addns
VOLUME /var/lib/addns
EXPOSE 53/udp 53/tcp 3000/tcp
CMD ["addns", "--config", "/etc/addns/config.toml"]
