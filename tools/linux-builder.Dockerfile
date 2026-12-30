# Linux(.deb) 빌드·시험 환경. 가장 오래 지원하는 Ubuntu 24.04에서 빌드해 24.04 이상에서 실행되게 한다.
FROM ubuntu:24.04
ENV DEBIAN_FRONTEND=noninteractive
RUN apt-get update && apt-get install -y --no-install-recommends \
    build-essential ca-certificates curl file pkg-config unzip git \
    libwebkit2gtk-4.1-dev libgtk-3-dev librsvg2-dev libssl-dev libxdo-dev \
    fonts-nanum tesseract-ocr tesseract-ocr-kor tesseract-ocr-eng python3 unzip xdg-utils \
    libreoffice-writer libreoffice-impress gnome-keyring dbus xvfb
ENV RUSTUP_HOME=/opt/rustup CARGO_HOME=/opt/cargo
RUN curl -fsSL https://sh.rustup.rs | sh -s -- -y --profile minimal --default-toolchain stable \
 && curl -fsSL https://github.com/tauri-apps/tauri/releases/download/tauri-cli-v2.13.0/cargo-tauri-x86_64-unknown-linux-gnu.tgz | tar -xz -C /opt/cargo/bin \
 && chmod -R a+rwX /opt/cargo /opt/rustup
ENV PATH=/opt/cargo/bin:/usr/local/sbin:/usr/local/bin:/usr/sbin:/usr/bin:/sbin:/bin
