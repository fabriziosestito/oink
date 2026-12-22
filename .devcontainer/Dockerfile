# Toolchain for the Nintendo 3DS player (players/3ds).
#
# devkitPro has no Wolfi package, so its tree comes from the official image.
# Its binaries need only glibc and libstdc++, which Wolfi has.
FROM devkitpro/devkitarm:20260610@sha256:116afba8df8453961de2936ffab20dd441edf4d682856c1ec8b0e53d7ed0bbf5 AS devkitpro

FROM cgr.dev/chainguard/wolfi-base:latest@sha256:349d1adbd25aa286f696c7b98fecf82e61949dffb6bc10f408958125ef678464

RUN apk add --no-cache bash build-base clang-21 curl git imagemagick-7 libstdc++ openssh-client openssl-dev pkgconf rustup

COPY --from=devkitpro /opt/devkitpro /opt/devkitpro

ENV DEVKITPRO=/opt/devkitpro \
    DEVKITARM=/opt/devkitpro/devkitARM \
    PATH=/home/nonroot/.cargo/bin:/opt/devkitpro/tools/bin:/opt/devkitpro/devkitARM/bin:/usr/local/bin:/usr/bin:/bin:/usr/sbin:/sbin

USER nonroot

# The 3DS target has no prebuilt std, so the build needs nightly and rust-src.
RUN rustup-init -y --no-modify-path --profile minimal --default-toolchain nightly-2026-12-16 \
        -c rust-src -c clippy -c rustfmt \
    && cargo install --locked cargo-3ds@0.1.5
