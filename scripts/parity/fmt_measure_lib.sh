#!/usr/bin/env bash
# Lo común de los fmt_measure.sh de cada lenguaje: correr un script en la imagen de Rust con el corpus
# en /v, y medir `kerbo fmt` contra lo que dejó la herramienta de referencia en /v/<referencia>_<versión>.
# Deja repo_dir, parity (la carpeta de trabajo de la paridad) y target_dir. Cada script define
# CACHE_VOLUME, WORK_VOLUME, CPUS y MEMORY, y para medir:
#   REFERENCE       prefijo de las carpetas de la referencia en /v (prettier, ruff, gjf)
#   REFERENCE_NAME  cómo se nombra en el resumen (Prettier, ruff, gjf)
#   FILE_GLOB       qué archivos cuentan ("*", "*.java", "*.py")
#   SOURCE_SUFFIX   la extensión como expresión de sed, para leer el log de kerbo ("", "\.java")
#   KERBO_FLAG      una opción para `kerbo fmt`, o vacío

shopt -s inherit_errexit
lib_dir="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
repo_dir="$(cd "${lib_dir}/../.." && { pwd -W 2>/dev/null || pwd; })"
parity="${KERBO_PARITY:-$(cd "${lib_dir}/../.." && pwd)/.parity}"
target_dir="/cache/target/$(basename "${repo_dir}")"

corpus_volume() {
  "${lib_dir}/corpus_volume.sh" "${parity}/corpus" kerbo-corpus
}

run() {
  local image
  image="$(docker images --format '{{.Repository}}:{{.Tag}}' quality-rust)"
  image="${image%%$'\n'*}"
  MSYS_NO_PATHCONV=1 docker run --rm -i -m "${MEMORY:?}" --cpus="${CPUS:?}" \
    -v "${repo_dir}:/src:ro" -w /src -v "${CACHE_VOLUME:?}:/cache" -v "${WORK_VOLUME:?}:/v" \
    -e CARGO_HOME=/cache/cargo -e CARGO_TARGET_DIR="${target_dir}" -e KERBO="${target_dir}/parity/kerbo" \
    -e KERBO_FLAG="${KERBO_FLAG:-}" -e REFERENCE="${REFERENCE:-}" -e REFERENCE_NAME="${REFERENCE_NAME:-}" \
    -e FILE_GLOB="${FILE_GLOB:-*}" -e SOURCE_SUFFIX="${SOURCE_SUFFIX:-}" \
    -e CARGO_BUILD_JOBS="${CPUS:?}" -e CARGO_TERM_COLOR=never -e RUSTFLAGS="-C link-arg=-fuse-ld=mold" \
    "${image}" bash -euo pipefail -s -- "$@"
}

show_difference() {
  run "$1" <<'SHOW'
{ diff "/v/${REFERENCE}_orig/$1" "/v/kerbo_orig/$1" || true; } | head -n 80
SHOW
}

measure() {
  run <<'MEASURE'
cargo build --profile parity --locked --bin kerbo 2>&1 | tail -n 1
kerbo="${KERBO}"
for version in orig crlf second; do
  rm -rf "/v/kerbo_${version}"
  cp -a "/v/${version}" "/v/kerbo_${version}"
  (cd "/v/kerbo_${version}" && "${kerbo}" fmt ${KERBO_FLAG:+"${KERBO_FLAG}"} . >"/v/kerbo_${version}.log" 2>&1) || true
  sed -n "s#^kerbo: \\(.*${SOURCE_SUFFIX}\\):[0-9]*: .*quedó como estaba\$#\\1#p" "/v/kerbo_${version}.log" | sed 's#^\./##' | sort -u >"/v/untouched_${version}.txt"
  { diff -rq "/v/${REFERENCE}_${version}" "/v/kerbo_${version}" || true; } |
    sed -n "s#^Files /v/${REFERENCE}_${version}/\(.*\) and .* differ\$#\1#p" | sort >"/v/differ_${version}.txt"
  comm -23 "/v/differ_${version}.txt" "/v/untouched_${version}.txt" >"/v/diff_${version}.txt"
  total="$(find "/v/${version}" -type f -name "${FILE_GLOB}" | wc -l)"
  untouched="$(wc -l <"/v/untouched_${version}.txt")"
  echo "${version}: $((total - untouched)) formateados de ${total}; $(wc -l <"/v/diff_${version}.txt") distintos de ${REFERENCE_NAME}; ${untouched} que kerbo deja como están"
done
echo "== motivos de lo que queda como está (orig)"
sed -n "s#^kerbo: .*${SOURCE_SUFFIX}:[0-9]*: \\(.*\\)\$#\\1#p" /v/kerbo_orig.log | sort | uniq -c | sort -rn | head -n 40
for version in orig crlf second; do
  echo "== distintos (${version})"
  head -n 40 "/v/diff_${version}.txt"
done
MEASURE
}
