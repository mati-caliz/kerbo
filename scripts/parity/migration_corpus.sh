#!/usr/bin/env bash
# Mide las migraciones de un framework contra la referencia de su reference.sh: kerbo corre sobre la
# carpeta de migraciones del repo del corpus (la que da `compare.py --apps-root`) y el compare.py del
# framework cruza sus avisos con los de squawk por migración, regla y cantidad.
# Uso: migration_corpus.sh <carpeta del framework> <repo por defecto> <lenguaje> [--skip-kerbo] [repo]
set -euo pipefail
unset MSYS_NO_PATHCONV
framework="$1" default_repo="$2" language="$3"
shift 3
here="$(cd "$(dirname "$0")" && pwd)"
parity="${KERBO_PARITY:-$(cd "${here}/../.." && pwd)/.parity}"
skip_kerbo=""
if [[ "${1:-}" == "--skip-kerbo" ]]; then
  skip_kerbo=1
  shift
fi
corpus_repo="${1:-${default_repo}}"
apps_root="$(python "${framework}/compare.py" --apps-root "${corpus_repo}" | tr -d '\r')"
mkdir -p "${framework}/out"
if [[ -z "${skip_kerbo}" ]]; then
  corpus="$("${here}/corpus_volume.sh" "${parity}/corpus" kerbo-corpus)"
  out="$(cd "${framework}/out" && pwd -W)"
  "${here}/kerbo_on_corpus.sh" "${corpus}" "${out}" "
      cd /c && /cache/target/kerbo-dev/parity/kerbo check --language ${language} --format json --no-cache ${apps_root} > /o/${corpus_repo}.json 2> /o/kerbo.log || true
      tail -1 /o/kerbo.log"
fi
python "${framework}/compare.py" "${corpus_repo}"
