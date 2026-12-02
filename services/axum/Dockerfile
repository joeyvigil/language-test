FROM rust:1-slim-bookworm AS build
WORKDIR /app

# Cache dependency builds separately from source changes.
COPY Cargo.toml Cargo.lock ./
RUN mkdir src && echo "fn main() {}" > src/main.rs && cargo build --release && rm -rf src

COPY src ./src
RUN touch src/main.rs && cargo build --release

FROM debian:bookworm-slim
COPY --from=build /app/target/release/bench-axum /usr/local/bin/bench-axum
EXPOSE 8080
CMD ["bench-axum"]
