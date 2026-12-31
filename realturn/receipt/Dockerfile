# proof-check, from this repo's root: docker build -f realturn/receipt/Dockerfile .
FROM rust:1.97-bookworm AS build
WORKDIR /src
COPY realturn/kit/program/IMAGE_ID realturn/kit/program/IMAGE_ID
COPY realturn/receipt realturn/receipt
RUN cargo build --release --locked --manifest-path realturn/receipt/Cargo.toml
FROM gcr.io/distroless/cc-debian12:nonroot
COPY --from=build /src/realturn/receipt/target/release/proof-check /proof-check
ENTRYPOINT ["/proof-check"]
