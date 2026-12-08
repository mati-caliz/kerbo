#!/usr/bin/env bash
# Mide las reglas de Python contra ruff en los diez repos de .parity/corpus: ruff.json y kerbo.json
# en out/, comparados por archivo, línea, columna y regla.
# Uso: scripts/parity/python/corpus.sh [--skip-ruff] [--skip-kerbo] [reglas de compare.py...]
set -euo pipefail
unset MSYS_NO_PATHCONV
here="$(cd "$(dirname "$0")" && pwd)"
parity="${KERBO_PARITY:-$(cd "${here}/../../.." && pwd)/.parity}"
readonly CORPUS_PATHS=(requests fastapi flask django pydantic sqlalchemy ipython ansible sympy cpython/Lib)
mkdir -p "${here}/out"
skip_ruff=""
skip_kerbo=""
while [[ "${1:-}" == "--skip-ruff" ]] || [[ "${1:-}" == "--skip-kerbo" ]]; do
  [[ "$1" == "--skip-ruff" ]] && skip_ruff=1
  [[ "$1" == "--skip-kerbo" ]] && skip_kerbo=1
  shift
done
if [[ -z "${skip_ruff}" ]]; then
  wanted="$(python "${here}/../versions.py" version ruff)"
  installed="$("${parity}/ruff/ruff.exe" --version | cut -d" " -f2)"
  [[ "${installed}" == "${wanted}" ]] || { echo "ruff ${installed} en .parity/ruff, versions.toml pide ${wanted}" >&2; exit 1; }
  select_codes="$(python "${here}/compare.py" --select-codes)"
  (cd "${parity}/corpus" && "${parity}/ruff/ruff.exe" check --isolated --no-cache --exit-zero --output-format json \
    --select "${select_codes}" "${CORPUS_PATHS[@]}" > "${here}/out/ruff.json")
fi
if [[ -z "${skip_kerbo}" ]]; then
  corpus="$("${here}/../corpus_volume.sh" "${parity}/corpus" kerbo-corpus)"
  out_path="$(cd "${here}/out" && pwd -W)"
  "${here}/../kerbo_on_corpus.sh" "${corpus}" "${out_path}" '
      cd /c && /cache/target/kerbo-dev/parity/kerbo check --language python --format json --no-cache '"${CORPUS_PATHS[*]}"' > /o/kerbo.json 2> /o/kerbo.log || true
      tail -1 /o/kerbo.log'
fi
python "${here}/compare.py" "$@"
