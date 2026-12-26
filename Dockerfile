# syntax=docker/dockerfile:1.7

FROM rust:1.97.1-bookworm AS build
WORKDIR /usr/local/src/sourcing-cert
COPY . .
RUN --mount=type=cache,target=/usr/local/cargo/registry \
    --mount=type=cache,id=sourcing-cert-target,target=/usr/local/src/sourcing-cert/target \
    cargo build --release --locked -p sourcing-cert \
    && install -m 0755 target/release/sourcing-cert /usr/local/bin/sourcing-cert

FROM gcr.io/distroless/cc-debian12:nonroot@sha256:9dac0a79194e45a7da0158a9c6da57b217585af0786db3845d1f0ec1a0dd182f
COPY --from=build /usr/local/bin/sourcing-cert /usr/local/bin/sourcing-cert
USER 65532:65532
ENTRYPOINT ["/usr/local/bin/sourcing-cert"]
