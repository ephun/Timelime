FROM rust:1-slim AS build
WORKDIR /src
COPY . .
RUN cargo build --locked --release

FROM debian:stable-slim
RUN useradd --system --uid 10001 --create-home timelime
COPY --from=build /src/target/release/timelime /usr/local/bin/timelime
USER timelime
WORKDIR /data
ENV TIMELIME_ADDRESS=0.0.0.0:6180 TIMELIME_DATABASE=/data/timelime.db
EXPOSE 6180
VOLUME ["/data"]
ENTRYPOINT ["timelime"]
