FROM rust:1.83-slim AS builder
WORKDIR /app
COPY Cargo.toml ./
COPY src ./src
COPY static ./static
RUN cargo build --release

FROM debian:bookworm-slim
RUN apt-get update && apt-get install -y ca-certificates && rm -rf /var/lib/apt/lists/*
WORKDIR /app
COPY --from=builder /app/target/release/wa-notif-server /usr/local/bin/wa-notif-server
ENV BIND_ADDR=0.0.0.0:3000
ENV DB_PATH=/data/notifications.db
ENV API_KEY=ganti-api-key-rahasia
VOLUME ["/data"]
EXPOSE 3000
CMD ["wa-notif-server"]
