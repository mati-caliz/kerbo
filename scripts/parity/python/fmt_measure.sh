#!/usr/bin/env bash
# Mide `kerbo fmt` de Python contra `ruff format` sobre los `.py` del corpus de Python, en el
# volumen `fmt-parity-python`: `/v/orig` (los archivos como están), `/v/ruff_orig` (lo que deja
# `ruff format --isolated`, con sus errores en `/v/ruff_orig.err`) y `/v/kerbo_orig` (lo que deja
# kerbo, con su log en `/v/kerbo_orig.log`), y lo mismo con `crlf` (el corpus con CRLF) y `second` (lo que deja ruff, formateado otra vez). Mientras el formateador esté incompleto, un archivo con
# sintaxis que kerbo todavía no formatea queda como está y no cuenta como distinto: cuenta como
# pendiente. Distinto es el que kerbo escribió y no quedó igual que el de ruff.
#
#   heavy_lock.py -- bash scripts/parity/python/fmt_measure.sh prepare   (una vez, o al subir ruff)
#   heavy_lock.py -- bash scripts/parity/python/fmt_measure.sh
#   heavy_lock.py -- bash scripts/parity/python/fmt_measure.sh show django/django/apps/config.py
#
# Con FMT_STUBS=1 mide los `.pyi` de typeshed, en el volumen `fmt-parity-pyi`.
set -euo pipefail
unset MSYS_NO_PATHCONV

readonly CACHE_VOLUME="rust-quality-cache"
readonly CPUS=8
readonly MEMORY="16g"
if [[ "${FMT_STUBS:-}" == "1" ]]; then
  readonly WORK_VOLUME="fmt-parity-pyi"
  readonly CORPUS_PATHS="typeshed"
  readonly EXTENSION="pyi"
else
  readonly WORK_VOLUME="fmt-parity-python"
  readonly CORPUS_PATHS="requests fastapi flask django pydantic sqlalchemy ipython ansible sympy cpython/Lib"
  readonly EXTENSION="py"
fi

here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
# shellcheck source=scripts/parity/fmt_measure_lib.sh
source "${here}/../fmt_measure_lib.sh"

if [[ "${1:-}" == "prepare" ]]; then
  ruff_image="ghcr.io/astral-sh/ruff:$(python "${here}/../versions.py" version ruff)-alpine"
  corpus="$(corpus_volume)"
  MSYS_NO_PATHCONV=1 docker run --rm -i -m "${MEMORY}" --cpus="${CPUS}" -v "${corpus}:/c:ro" -v "${WORK_VOLUME}:/v" \
    -e CORPUS_PATHS="${CORPUS_PATHS}" -e EXTENSION="${EXTENSION}" --entrypoint sh "${ruff_image}" -eu -s <<'PREPARE'
rm -rf /v/orig /v/ruff_orig
mkdir -p /v/orig
cd /c
for path in ${CORPUS_PATHS}; do
  find "${path}" -name "*.${EXTENSION}" -type f | while read -r file; do
    mkdir -p "/v/orig/$(dirname "${file}")"
    cp "${file}" "/v/orig/${file}"
  done
done
cp -a /v/orig /v/ruff_orig
cd /v/ruff_orig
ruff format --isolated --no-cache --config "exclude = []" . >/v/ruff_orig.out 2>/v/ruff_orig.err || true
tail -n 1 /v/ruff_orig.out
rm -rf /v/crlf /v/ruff_crlf /v/second /v/ruff_second
cp -a /v/orig /v/crlf
find /v/crlf -name "*.${EXTENSION}" -type f -exec sed -i 's/$/
/' {} +
cp -a /v/crlf /v/ruff_crlf
(cd /v/ruff_crlf && ruff format --isolated --no-cache --config "exclude = []" . >/v/ruff_crlf.out 2>/v/ruff_crlf.err) || true
cp -a /v/ruff_orig /v/second
cp -a /v/ruff_orig /v/ruff_second
(cd /v/ruff_second && ruff format --isolated --no-cache --config "exclude = []" . >/v/ruff_second.out 2>/v/ruff_second.err) || true
echo "$(find /v/orig -name "*.${EXTENSION}" | wc -l) archivos; $(grep -c '^error' /v/ruff_orig.err || true) que ruff no formatea"
PREPARE
  exit 0
fi

readonly REFERENCE="ruff" REFERENCE_NAME="ruff" FILE_GLOB="*.${EXTENSION}" SOURCE_SUFFIX="\\.${EXTENSION}"
if [[ "${1:-}" == "show" ]]; then
  show_difference "$2"
  exit 0
fi

measure
