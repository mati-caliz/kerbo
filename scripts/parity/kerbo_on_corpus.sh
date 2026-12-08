#!/usr/bin/env bash
# Compila kerbo con el perfil parity en la imagen del gate y corre el script dado con el corpus en /c
# (sólo lectura) y la carpeta de salida en /o. El binario queda en /cache/target/kerbo-dev/parity/kerbo.
# Uso: kerbo_on_corpus.sh <volumen o carpeta del corpus> <carpeta de salida> <script de bash>
set -euo pipefail
corpus="$1" out="$2" script="$3"
here="$(cd "$(dirname "$0")" && pwd)"
repo="$(cd "${here}/../.." && pwd -W)"
image="$(docker images --format '{{.Repository}}:{{.Tag}}' quality-rust | head -1)"
MSYS_NO_PATHCONV=1 docker run --rm -m 16g --cpus=8 -v "${repo}:/src:ro" -w /src -v rust-quality-cache:/cache \
  -v "${corpus}:/c:ro" -v "${out}:/o" \
  -e CARGO_HOME=/cache/cargo -e CARGO_TARGET_DIR=/cache/target/kerbo-dev -e CARGO_BUILD_JOBS=8 -e CARGO_TERM_COLOR=never -e RUSTFLAGS="-C link-arg=-fuse-ld=mold" \
  "${image}" bash -euo pipefail -c "cargo build --profile parity --locked --bin kerbo 2>&1 | tail -1
${script}"
