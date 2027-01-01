# From the root of the repository: docker build -f crates/y3p-server/Dockerfile -t y3p-server .

# Any version from 1.89 on. That of `rust-toolchain.toml` can be too new to have an image.
FROM rust:1.100.1-alpine AS build
WORKDIR /y3p
COPY Cargo.toml Cargo.lock ./
COPY crates crates
RUN cargo build --release --locked -p y3p-server
# A new volume gets the owner and the permissions of this folder. Not with `COPY --chmod`: before Docker 29, that
# leaves the folder itself open to others, and then the server does not start.
RUN mkdir -p /image/data && chmod 700 /image/data && chown 10001:10001 /image/data
# The notices that everybody who passes the image on must keep
COPY LICENSE ./
COPY scripts/licenses.mjs scripts/
RUN apk add --no-cache nodejs && node scripts/licenses.mjs y3p-server > /licenses.txt

FROM scratch
COPY --from=build /y3p/target/release/y3p-server /y3p-server
COPY --from=build /licenses.txt /licenses.txt
COPY --from=build /image/ /
USER 10001:10001
ENV Y3P_DATA=/data
VOLUME /data
EXPOSE 8420
HEALTHCHECK --interval=60s --timeout=10s --start-period=10s CMD ["/y3p-server", "health"]
ENTRYPOINT ["/y3p-server"]
CMD ["serve", "--listen", "0.0.0.0:8420"]
