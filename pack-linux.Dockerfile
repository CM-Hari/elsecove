# A machine that can build, test and pack the Linux version. Make it with the number of your own account:
#   docker build --build-arg UID=$(id -u) -t elsecove-build -f pack-linux.Dockerfile .
FROM ubuntu:24.04
ENV DEBIAN_FRONTEND=noninteractive
RUN apt-get update && apt-get install -y --no-install-recommends ca-certificates curl build-essential pkg-config libgtk-4-dev libwebkitgtk-6.0-dev \
    xvfb openbox picom xdotool x11-utils imagemagick dbus dbus-x11 libgl1-mesa-dri fonts-dejavu-core adwaita-icon-theme gsettings-desktop-schemas \
    openssh-client openssh-server nodejs iproute2 procps lsof rsync file && rm -rf /var/lib/apt/lists/*
ARG UID
RUN useradd -m -u ${UID} -s /bin/bash dev
USER dev
WORKDIR /home/dev
RUN curl -fsSO https://static.rust-lang.org/rustup/dist/x86_64-unknown-linux-gnu/rustup-init && curl -fsS https://static.rust-lang.org/rustup/dist/x86_64-unknown-linux-gnu/rustup-init.sha256 | awk '{print $1"  rustup-init"}' | sha256sum -c - \
    && chmod +x rustup-init && ./rustup-init -y --no-modify-path --profile minimal --default-toolchain 1.101.0 -c clippy -c rustfmt && rm rustup-init
ENV PATH=/home/dev/.cargo/bin:/usr/local/sbin:/usr/local/bin:/usr/sbin:/usr/bin:/sbin:/bin
