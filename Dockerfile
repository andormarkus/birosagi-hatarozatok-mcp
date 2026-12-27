# syntax=docker/dockerfile:1
FROM rust:1-slim-trixie AS builder
WORKDIR /app
# Dependencies first, against an empty main, so source edits don't rebuild them.
COPY Cargo.toml Cargo.lock ./
RUN mkdir src && echo 'fn main() {}' > src/main.rs && cargo build --release --locked
COPY src ./src
# Declared after the dependency layer, so a new version doesn't rebuild it.
ARG APP_VERSION
RUN touch src/main.rs && cargo build --release --locked

FROM debian:trixie-slim
RUN useradd --uid 1000 --no-create-home --home-dir /data app \
 && mkdir -p /data && chown app /data
COPY --from=builder /app/target/release/birosagi-hatarozatok-mcp /usr/local/bin/
COPY LICENSE /usr/share/licenses/birosagi-hatarozatok-mcp/
USER app
EXPOSE 23819
VOLUME /data
ENTRYPOINT ["birosagi-hatarozatok-mcp"]
