#!/usr/bin/env bash
# Mide `kerbo fmt --java` contra google-java-format sobre los `.java` del corpus de Java, en el
# volumen `fmt-parity-java`: `/v/orig` (los archivos como están), `/v/gjf_orig` (lo que deja gjf,
# con sus errores en `/v/gjf_orig.err`) y `/v/kerbo_orig` (lo que deja kerbo, con su log en
# `/v/kerbo_orig.log`), y lo mismo con `crlf` (el corpus con CRLF) y `second` (lo que deja gjf,
# formateado otra vez). Mientras el formateador esté incompleto, un archivo con sintaxis que kerbo
# todavía no formatea queda como está y cuenta como pendiente, no como distinto.
#
# GJF_MODE=core (por defecto mientras se porta) corre gjf sin ordenar ni sacar imports, sin
# reescribir javadoc, sin partir cadenas largas y sin reordenar modificadores; GJF_MODE=full, con
# todo, como lo usa cualquiera. Cada modo tiene su volumen.
#
#   heavy_lock.py -- bash scripts/parity/java/fmt_measure.sh prepare   (una vez, o al subir gjf)
#   heavy_lock.py -- bash scripts/parity/java/fmt_measure.sh
#   heavy_lock.py -- bash scripts/parity/java/fmt_measure.sh show guava/guava/src/com/google/common/base/Ascii.java
#   heavy_lock.py -- bash scripts/parity/java/fmt_measure.sh lines [motivo]   (la línea de cada archivo que quedó
#                                                                             como estaba por ese motivo)
set -euo pipefail
unset MSYS_NO_PATHCONV

readonly CACHE_VOLUME="rust-quality-cache"
readonly CPUS=8
readonly MEMORY="16g"
readonly CORPUS_PATHS="commons-lang guava jenkins junit4 maven"
readonly GJF_IMAGE="debian:bookworm-slim"
readonly CORE_FLAGS="--skip-sorting-imports --skip-removing-unused-imports --skip-reflowing-long-strings --skip-javadoc-formatting --skip-reordering-modifiers"
if [ "${GJF_MODE:-core}" = "full" ]; then
  readonly WORK_VOLUME="fmt-parity-java-full"
  readonly GJF_FLAGS=""
  readonly KERBO_FLAG="--java"
else
  readonly WORK_VOLUME="fmt-parity-java"
  readonly GJF_FLAGS="${CORE_FLAGS}"
  readonly KERBO_FLAG="--java=core"
fi

here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
repo_dir="$(cd "$here/../../.." && { pwd -W 2>/dev/null || pwd; })"
parity="${KERBO_PARITY:-$(cd "$here/../../.." && pwd)/.parity}"

if [ "${1:-}" = "prepare" ]; then
  gjf_version="$(python "$here/../versions.py" version google-java-format)"
  gjf_dir="${parity}/gjf"
  gjf_binary="google-java-format_linux-x86-64"
  if [ ! -f "${gjf_dir}/${gjf_version}/${gjf_binary}" ]; then
    mkdir -p "${gjf_dir}/${gjf_version}"
    gh release download "v${gjf_version}" -R google/google-java-format -p "${gjf_binary}" -D "${gjf_dir}/${gjf_version}" --clobber
  fi
  gjf_mount="$(cd "${gjf_dir}/${gjf_version}" && { pwd -W 2>/dev/null || pwd; })"
  corpus="$("$here/../corpus_volume.sh" "$parity/corpus" kerbo-corpus)"
  MSYS_NO_PATHCONV=1 docker run --rm -i -m "${MEMORY}" --cpus="${CPUS}" -v "${corpus}:/c:ro" -v "${WORK_VOLUME}:/v" \
    -v "${gjf_mount}:/gjf:ro" -e CORPUS_PATHS="${CORPUS_PATHS}" -e GJF_FLAGS="${GJF_FLAGS}" -e CPUS="${CPUS}" \
    --entrypoint sh "${GJF_IMAGE}" -eu -s <<'PREPARE'
cp /gjf/google-java-format_linux-x86-64 /usr/local/bin/gjf
chmod +x /usr/local/bin/gjf
format_tree() {
  (cd "$1" && find . -name '*.java' -type f -print0 | xargs -0 -n 100 -P "${CPUS}" gjf --replace ${GJF_FLAGS} 2>>"$2" || true)
}
rm -rf /v/orig /v/gjf_orig /v/crlf /v/gjf_crlf /v/second /v/gjf_second
mkdir -p /v/orig
cd /c
for path in ${CORPUS_PATHS}; do
  find "${path}" -name '*.java' -type f | while read -r file; do
    mkdir -p "/v/orig/$(dirname "${file}")"
    cp "${file}" "/v/orig/${file}"
  done
done
cp -a /v/orig /v/gjf_orig
: >/v/gjf_orig.err
format_tree /v/gjf_orig /v/gjf_orig.err
cp -a /v/orig /v/crlf
find /v/crlf -name '*.java' -type f -exec sed -i 's/\r*$/\r/' {} +
cp -a /v/crlf /v/gjf_crlf
: >/v/gjf_crlf.err
format_tree /v/gjf_crlf /v/gjf_crlf.err
cp -a /v/gjf_orig /v/second
cp -a /v/gjf_orig /v/gjf_second
: >/v/gjf_second.err
format_tree /v/gjf_second /v/gjf_second.err
echo "$(find /v/orig -name '*.java' | wc -l) archivos; $(grep -c 'error:' /v/gjf_orig.err || true) errores de gjf"
PREPARE
  exit 0
fi

image="$(docker images --format '{{.Repository}}:{{.Tag}}' quality-rust | head -1)"
target_dir="/cache/target/$(basename "${repo_dir}")"
run() {
  MSYS_NO_PATHCONV=1 docker run --rm -i -m "${MEMORY}" --cpus="${CPUS}" \
    -v "${repo_dir}:/src:ro" -w /src -v "${CACHE_VOLUME}:/cache" -v "${WORK_VOLUME}:/v" \
    -e CARGO_HOME=/cache/cargo -e CARGO_TARGET_DIR="${target_dir}" -e KERBO="${target_dir}/parity/kerbo" -e KERBO_FLAG="${KERBO_FLAG}" \
    -e CARGO_BUILD_JOBS="${CPUS}" -e CARGO_TERM_COLOR=never -e RUSTFLAGS="-C link-arg=-fuse-ld=mold" \
    "${image}" bash -euo pipefail -s -- "$@"
}

if [ "${1:-}" = "lines" ]; then
  run "${2:-un token que el formateador no esperaba}" <<'LINES'
grep -F "todavía no formatea \`$1\`" /v/kerbo_orig.log | sed -n 's#^kerbo: \./\(.*\.java\):\([0-9]*\): .*#\1 \2#p' |
  while read -r file line; do
    printf '%s:%s: %s\n' "${file}" "${line}" "$(sed -n "${line}p" "/v/orig/${file}" | sed 's/^ *//' | cut -c1-150)"
  done
LINES
  exit 0
fi

if [ "${1:-}" = "show" ]; then
  run "$2" <<'SHOW'
{ diff "/v/gjf_orig/$1" "/v/kerbo_orig/$1" || true; } | head -n 80
SHOW
  exit 0
fi

run <<'MEASURE'
cargo build --profile parity --locked --bin kerbo 2>&1 | tail -n 1
kerbo="${KERBO}"
for version in orig crlf second; do
  rm -rf "/v/kerbo_${version}"
  cp -a "/v/${version}" "/v/kerbo_${version}"
  (cd "/v/kerbo_${version}" && "${kerbo}" fmt "${KERBO_FLAG}" . >"/v/kerbo_${version}.log" 2>&1) || true
  sed -n 's#^kerbo: \(.*\.java\):[0-9]*: .*quedó como estaba$#\1#p' "/v/kerbo_${version}.log" | sed 's#^\./##' | sort -u >"/v/untouched_${version}.txt"
  { diff -rq "/v/gjf_${version}" "/v/kerbo_${version}" || true; } |
    sed -n "s#^Files /v/gjf_${version}/\(.*\) and .* differ\$#\1#p" | sort >"/v/differ_${version}.txt"
  comm -23 "/v/differ_${version}.txt" "/v/untouched_${version}.txt" >"/v/diff_${version}.txt"
  total="$(find "/v/${version}" -name '*.java' | wc -l)"
  untouched="$(wc -l <"/v/untouched_${version}.txt")"
  echo "${version}: $((total - untouched)) formateados de ${total}; $(wc -l <"/v/diff_${version}.txt") distintos de gjf; ${untouched} que kerbo deja como están"
done
echo "== motivos de lo que queda como está (orig)"
sed -n 's#^kerbo: .*\.java:[0-9]*: \(.*\)$#\1#p' /v/kerbo_orig.log | sort | uniq -c | sort -rn | head -n 40
for version in orig crlf second; do
  echo "== distintos (${version})"
  head -n 40 "/v/diff_${version}.txt"
done
MEASURE
