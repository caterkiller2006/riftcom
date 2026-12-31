# Serveur Riftcom : un programme seul, sans système autour, lancé sans droits d'administrateur.
# Construire soi-même : docker build -t riftcom-server .
FROM rust:1-alpine AS build
RUN apk add --no-cache musl-dev
WORKDIR /src
COPY . .
ENV CARGO_PROFILE_RELEASE_STRIP=true
RUN cargo build --release --locked -p riftcom-server
# Le dossier des données appartient dès le départ au compte du serveur (10001) : un volume neuf en hérite.
RUN mkdir -p -m 0700 /out/data

FROM scratch
LABEL org.opencontainers.image.title="Riftcom Server" \
      org.opencontainers.image.description="Encrypted voice chat server" \
      org.opencontainers.image.source="https://github.com/caterkiller2006/riftcom" \
      org.opencontainers.image.licenses="MPL-2.0"
COPY --from=build /src/target/release/riftcom-server /usr/local/bin/riftcom-server
COPY --from=build --chown=10001:10001 /out/ /
# Le script de gestion qui va avec cette version : « riftcom-docker update » le reprend d'ici.
COPY --chmod=0755 deploy/docker/install-docker.sh /riftcom-docker
ENV PATH=/usr/local/bin RIFTCOM_DATA=/data
USER 10001:10001
VOLUME /data
EXPOSE 9987/udp
ENTRYPOINT ["riftcom-server"]
