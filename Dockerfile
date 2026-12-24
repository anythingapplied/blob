# Production image: build the React client, then the Rust API, then a slim
# runtime that serves both from one origin.
FROM node:22-bookworm AS frontend
WORKDIR /app/frontend
COPY frontend/package.json frontend/package-lock.json ./
RUN npm ci
COPY frontend/ ./
COPY The_Blob_that_ate_the_city_Final.png /app/
RUN npm run build

FROM rust:bookworm AS backend
WORKDIR /app
COPY Cargo.toml Cargo.lock ./
COPY blob-core ./blob-core
COPY blob-api ./blob-api
RUN cargo build --release --locked

FROM debian:bookworm-slim
RUN apt-get update \
    && apt-get install -y --no-install-recommends ca-certificates \
    && rm -rf /var/lib/apt/lists/*
WORKDIR /app
RUN mkdir -p /data
COPY --from=backend /app/target/release/blob-api /app/blob-api
COPY --from=frontend /app/frontend/dist /app/frontend/dist
ENV PORT=3000
ENV DATA_DIR=/data
ARG GIT_COMMIT=unknown
ENV GIT_COMMIT=$GIT_COMMIT
EXPOSE 3000
CMD ["/app/blob-api"]
