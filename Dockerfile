FROM rust:1-bookworm AS build
WORKDIR /src
COPY Cargo.toml Cargo.lock ./
COPY src ./src
RUN cargo build --release --locked

FROM debian:bookworm-slim
RUN apt-get update && apt-get install -y --no-install-recommends ca-certificates curl \
    && rm -rf /var/lib/apt/lists/* && install -d -o 1000 -g 1000 /files
COPY --from=build /src/target/release/warracker-mcp /usr/local/bin/
USER 1000
ENV MCP_HTTP_ADDR=0.0.0.0:3000 WARRACKER_FILES_DIR=/files
EXPOSE 3000
HEALTHCHECK CMD curl -fsS http://127.0.0.1:3000/health || exit 1
ENTRYPOINT ["warracker-mcp"]
