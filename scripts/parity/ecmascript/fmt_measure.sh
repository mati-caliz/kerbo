#!/usr/bin/env bash
# Mide `kerbo fmt` de JavaScript y TypeScript contra Prettier con sus opciones por defecto (sin
# `.prettierrc` ni `.editorconfig`) sobre el corpus de ESLint, en el volumen `fmt-parity-ecmascript`:
# `/v/orig` (los archivos como están), `/v/prettier_orig` (lo que deja Prettier, con sus errores en
# `/v/prettier_orig.err`) y `/v/kerbo_orig` (lo que deja kerbo, con su log en `/v/kerbo_orig.log`), y
# lo mismo con `crlf` (el corpus con CRLF) y `second` (lo que deja Prettier, formateado otra vez).
# Un archivo que kerbo deja como está (sintaxis sin portar) cuenta como pendiente, no como distinto.
#
#   heavy_lock.py -- bash scripts/parity/ecmascript/fmt_measure.sh prepare   (una vez, o al subir Prettier)
#   heavy_lock.py -- bash scripts/parity/ecmascript/fmt_measure.sh
#   heavy_lock.py -- bash scripts/parity/ecmascript/fmt_measure.sh show express/lib/router/index.js
set -euo pipefail
unset MSYS_NO_PATHCONV

readonly CACHE_VOLUME="rust-quality-cache"
readonly WORK_VOLUME="fmt-parity-ecmascript"
readonly CPUS=8
readonly MEMORY="16g"
readonly CORPUS_PATHS="express react juice-shop zod vscode"
readonly EXTENSIONS="js jsx mjs cjs ts tsx mts cts"
here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
# shellcheck source=scripts/parity/fmt_measure_lib.sh
source "${here}/../fmt_measure_lib.sh"

if [[ "${1:-}" == "prepare" ]]; then
  prettier_version="$(python "${here}/../versions.py" version prettier)"
  node_image="$(python "${here}/../versions.py" image prettier)"
  corpus="$(corpus_volume)"
  MSYS_NO_PATHCONV=1 docker run --rm -i -m "${MEMORY}" --cpus="${CPUS}" -v "${corpus}:/c:ro" -v "${WORK_VOLUME}:/v" \
    -e CORPUS_PATHS="${CORPUS_PATHS}" -e EXTENSIONS="${EXTENSIONS}" -e PRETTIER_VERSION="${prettier_version}" \
    --entrypoint sh "${node_image}" -eu -s <<'PREPARE'
rm -rf /v/prettier /v/orig /v/prettier_orig /v/crlf /v/prettier_crlf /v/second /v/prettier_second
mkdir -p /v/prettier /v/orig
(cd /v/prettier && npm init -y >/dev/null && npm install --silent --no-audit --no-fund "prettier@${PRETTIER_VERSION}")
prettier="/v/prettier/node_modules/.bin/prettier"
cd /c
for path in ${CORPUS_PATHS}; do
  for extension in ${EXTENSIONS}; do
    find "${path}" -name "*.${extension}" -type f -not -path '*/node_modules/*'
  done
done | while read -r file; do
  mkdir -p "/v/orig/$(dirname "${file}")"
  cp "${file}" "/v/orig/${file}"
done
format_tree() {
  (cd "$1" && "${prettier}" --write --no-config --no-editorconfig --log-level warn . >"$2" 2>&1 || true)
}
cp -a /v/orig /v/prettier_orig
format_tree /v/prettier_orig /v/prettier_orig.err
cp -a /v/orig /v/crlf
find /v/crlf -type f -exec sed -i 's/\r*$/\r/' {} +
cp -a /v/crlf /v/prettier_crlf
format_tree /v/prettier_crlf /v/prettier_crlf.err
cp -a /v/prettier_orig /v/second
cp -a /v/prettier_orig /v/prettier_second
format_tree /v/prettier_second /v/prettier_second.err
echo "$(find /v/orig -type f | wc -l) archivos; $(grep -c '\[error\]' /v/prettier_orig.err || true) líneas de error de Prettier"
PREPARE
  exit 0
fi

readonly REFERENCE="prettier" REFERENCE_NAME="Prettier" FILE_GLOB="*" SOURCE_SUFFIX=""
if [[ "${1:-}" == "show" ]]; then
  show_difference "$2"
  exit 0
fi

measure
