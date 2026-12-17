# Multi-stage build: cargo-chef caches dependencies, the runtime image is slim.
# Optional build secret "ca": a CA bundle for builds behind a TLS-inspecting proxy.
FROM rust:1.97-slim AS chef
RUN --mount=type=secret,id=ca,required=false \
    if [ -f /run/secrets/ca ]; then export CARGO_HTTP_CAINFO=/run/secrets/ca; fi; \
    cargo install cargo-chef --locked
WORKDIR /app

FROM chef AS planner
COPY . .
RUN cargo chef prepare --recipe-path recipe.json

FROM chef AS builder
COPY --from=planner /app/recipe.json recipe.json
RUN --mount=type=secret,id=ca,required=false \
    if [ -f /run/secrets/ca ]; then export CARGO_HTTP_CAINFO=/run/secrets/ca; fi; \
    cargo chef cook --release --recipe-path recipe.json --bin orderbook
COPY . .
RUN cargo build --release --offline --bin orderbook

# distroless: glibc + CA certificates (needed for wss://ws.kraken.com), no shell.
FROM gcr.io/distroless/cc-debian12
WORKDIR /app
COPY --from=builder /app/target/release/orderbook /app/orderbook
COPY web ./web
COPY data ./data
ENV ADDR=0.0.0.0:8080
EXPOSE 8080
ENTRYPOINT ["/app/orderbook"]
CMD ["serve", "--mode", "live"]
