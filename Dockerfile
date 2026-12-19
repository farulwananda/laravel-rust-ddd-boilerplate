# One image for every process of the API: web (the HTTP server), the queue worker and the scheduler.
# docker-compose.yml picks the process per service through docker/entrypoint.sh.
FROM rust:1-bookworm AS build

# cmake and clang build aws-lc (TLS for DOKU, SMTP2GO and S3).
RUN apt-get update \
    && apt-get install -y --no-install-recommends cmake clang \
    && rm -rf /var/lib/apt/lists/*

WORKDIR /src

COPY . .
# Migrations and the schema are compiled into the binary; the cache mounts keep crates and build output between builds.
RUN --mount=type=cache,target=/usr/local/cargo/registry \
    --mount=type=cache,target=/src/target \
    cargo build --release --locked \
    && mkdir -p /out \
    && cp target/release/laravel-rust-ddd-boilerplate /out/app

FROM debian:bookworm-slim

# ca-certificates for DOKU, SMTP2GO and S3 over HTTPS; tzdata for time zones; wget for the healthcheck.
RUN apt-get update \
    && apt-get install -y --no-install-recommends ca-certificates tzdata wget \
    && rm -rf /var/lib/apt/lists/* \
    && groupadd --system app && useradd --system --gid app --home-dir /srv/app app

WORKDIR /srv/app

# The binary reads public/, resources/views (mail templates) and storage/ next to it at run time.
COPY --from=build /out/app ./app
COPY public ./public
COPY resources ./resources
COPY docker/entrypoint.sh ./entrypoint.sh
RUN mkdir -p storage/app storage/logs storage/framework \
    && chmod +x entrypoint.sh \
    && chown -R app:app storage

USER app

# Listen on every interface inside the container; the proxy in front reaches port 8000.
ENV SERVER_HOST=0.0.0.0 \
    SERVER_PORT=8000 \
    LOG_CHANNEL=stderr

EXPOSE 8000

ENTRYPOINT ["./entrypoint.sh"]
CMD ["web"]
