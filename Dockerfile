FROM rust:1.100.0-bookworm AS build
WORKDIR /app
RUN cargo install topcoat-cli --version 0.12.1 --locked
COPY . .
ENV SQLX_OFFLINE=true
RUN topcoat asset bundle --release --out /out/assets \
    && cp target/release/webserver /out/webserver \
    && cp -r assets/fonts /out/assets/fonts

FROM debian:bookworm-slim
RUN apt-get update \
    && apt-get install -y --no-install-recommends ca-certificates \
    && rm -rf /var/lib/apt/lists/* \
    && useradd --system --uid 10001 app
WORKDIR /app
COPY --from=build /out/ ./
USER app
ENV HOST=0.0.0.0 PORT=3000 LOG_FORMAT=json
EXPOSE 3000
STOPSIGNAL SIGTERM
CMD ["./webserver"]
