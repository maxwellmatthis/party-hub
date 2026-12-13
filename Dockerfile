# syntax=docker/dockerfile:1

FROM rust:alpine AS builder

RUN apk add --no-cache build-base pkgconf openssl-dev openssl-libs-static

WORKDIR /app
COPY Cargo.toml Cargo.lock ./
COPY src ./src
COPY openapi.yaml openapi.yaml
RUN cargo build --release

FROM alpine:latest AS runtime

RUN apk add --no-cache bash ca-certificates libgcc libssl3 sqlite openssl

WORKDIR /app

COPY --from=builder /app/target/release/party-hub /usr/local/bin/party-hub
COPY pages ./pages
COPY static ./static
COPY createAuthor.sh ./createAuthor.sh

RUN chmod 0755 /usr/local/bin/party-hub ./createAuthor.sh \
    && mkdir -p /data

ENV PUBLIC_VAPID_KEY_PATH=/run/party-hub/public_vapid_key.pem \
    PRIVATE_VAPID_KEY_PATH=/run/party-hub/private_vapid_key.pem \
    SQLITE_DB_PATH=/data/party.db \
    WEB_ASSETS_PATH=/app \
    PORT=8080 \
    ENV=prod

EXPOSE 8080

CMD ["/usr/local/bin/party-hub"]
