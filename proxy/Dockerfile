# L'image que Vercel construit et lance (README.md). Images de base épinglées par empreinte.
FROM ubuntu:24.04@sha256:541f4bc68ba6724c7bbf055e3f8e9fd1be134f690a5521a22e7904249ed82f09 AS build

# Blood va chercher ses dépendances avec git, et compile avec clang et ld.lld.
RUN apt-get update -qq \
 && DEBIAN_FRONTEND=noninteractive apt-get install -y -qq --no-install-recommends \
      ca-certificates curl git clang-19 lld-19 libc6-dev \
 && ln -s /usr/lib/llvm-19/bin/* /usr/local/bin/ \
 && rm -rf /var/lib/apt/lists/*

# À changer avec `toolchain` dans workspace.blood.
ARG BLOOD_VERSION=0.0.28
ARG BLOOD_SHA256=6722f48ec0407017595c0539682077132385607710f1657e3766884a6483365b
RUN curl -fsSL --proto '=https' --retry 3 -o /tmp/blood.tar.gz \
      "https://github.com/anomalyco/blood/releases/download/v$BLOOD_VERSION/blood-$BLOOD_VERSION-linux-x86_64.tar.gz" \
 && echo "$BLOOD_SHA256  /tmp/blood.tar.gz" | sha256sum --check --quiet \
 && mkdir /opt/blood \
 && tar -xzf /tmp/blood.tar.gz -C /opt/blood \
 && rm /tmp/blood.tar.gz
ENV PATH="/opt/blood:$PATH"

WORKDIR /src
COPY workspace.blood package.blood package.lock ./
RUN blood pkg fetch
COPY *.blood ./
# `generic` : la machine qui construit n'est pas celle qui sert.
RUN BLOOD_CPU=generic blood build --frozen -o /relay

# La glibc et les certificats racine, sans interpréteur de commandes.
FROM gcr.io/distroless/base-nossl-debian12@sha256:e35893f8ca1cabfbd60394af94899c20930c4615355adf97c5da660a51b61bca
COPY --from=build /relay /relay
# Vercel envoie les requêtes au port 80. L'ouvrir sans être root dépend d'un réglage de la
# machine que Vercel ne documente pas : le relais reste root, seul dans une image sans shell.
ENV PORT=80
EXPOSE 80
ENTRYPOINT ["/relay"]
