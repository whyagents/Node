# Build from the repository root: the keeper shares source files with the app.
#   docker build -f relay/Dockerfile .
FROM rust:1.96-bookworm AS builder
WORKDIR /build
COPY protocol/skills ./protocol/skills
COPY src-tauri/src/atp.rs src-tauri/src/audit_labor.rs src-tauri/src/audit_profile.rs src-tauri/src/wallet_link.rs ./src-tauri/src/
COPY keeper ./keeper
COPY relay ./relay
RUN cargo build --release --locked --manifest-path relay/Cargo.toml --bin cyphes-relay
RUN cargo build --release --locked --manifest-path keeper/Cargo.toml

FROM debian:bookworm-slim
RUN useradd --create-home --uid 10001 cyphes
COPY --from=builder /build/relay/target/release/cyphes-relay /usr/local/bin/
COPY --from=builder /build/keeper/target/release/why-keeper /usr/local/bin/
COPY relay/start.sh /usr/local/bin/start-why-network
RUN mkdir -p /var/lib/cyphes-relay && chown -R cyphes:cyphes /var/lib/cyphes-relay
USER cyphes
ENV CYPHES_RELAY_DATA_DIR=/var/lib/cyphes-relay
ENV CYPHES_RELAY_PORT=4001
ENV KEEPER_LISTEN=/ip4/0.0.0.0/tcp/4002
ENV KEEPER_WEB=0.0.0.0:8080
EXPOSE 4001/tcp
EXPOSE 4001/udp
EXPOSE 4002/tcp
EXPOSE 8080/tcp
VOLUME ["/var/lib/cyphes-relay"]
CMD ["start-why-network"]
