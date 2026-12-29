FROM rust:1-bookworm AS build
RUN rustup target add wasm32-unknown-unknown \
 && cargo install dioxus-cli --version 0.7.10 --locked \
 && cargo install sqlx-cli --version 0.9.0 --locked --no-default-features --features rustls,postgres
WORKDIR /src
COPY . .
ENV SQLX_OFFLINE=true
RUN MR_BUILD_ID=$(date -u +%Y%m%d-%H%M%S) dx bundle --package web --web --release

FROM debian:bookworm-slim
RUN apt-get update \
 && apt-get install -y --no-install-recommends ca-certificates \
 && rm -rf /var/lib/apt/lists/*
# A deploy sends only this folder to the machine, so everything the app needs is in it.
WORKDIR /meal-roulette
COPY --from=build /usr/local/cargo/bin/sqlx ./sqlx
COPY --from=build /src/target/dx/web/release/web/ ./
COPY --from=build /src/api/migrations ./migrations
ENV IP=127.0.0.1 PORT=8080
CMD ["./server"]
