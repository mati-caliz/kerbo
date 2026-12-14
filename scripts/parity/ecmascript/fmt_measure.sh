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
repo_dir="$(cd "$here/../../.." && { pwd -W 2>/dev/null || pwd; })"
parity="${KERBO_PARITY:-$(cd "$here/../../.." && pwd)/.parity}"

if [ "${1:-}" = "prepare" ]; then
  prettier_version="$(python "$here/../versions.py" version prettier)"
  node_image="$(python "$here/../versions.py" image prettier)"
  corpus="$("$here/../corpus_volume.sh" "$parity/corpus" kerbo-corpus)"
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

image="$(docker images --format '{{.Repository}}:{{.Tag}}' quality-rust | head -1)"
target_dir="/cache/target/$(basename "${repo_dir}")"
run() {
  MSYS_NO_PATHCONV=1 docker run --rm -i -m "${MEMORY}" --cpus="${CPUS}" \
    -v "${repo_dir}:/src:ro" -w /src -v "${CACHE_VOLUME}:/cache" -v "${WORK_VOLUME}:/v" \
    -e CARGO_HOME=/cache/cargo -e CARGO_TARGET_DIR="${target_dir}" -e KERBO="${target_dir}/parity/kerbo" \
    -e CARGO_BUILD_JOBS="${CPUS}" -e CARGO_TERM_COLOR=never -e RUSTFLAGS="-C link-arg=-fuse-ld=mold" \
    "${image}" bash -euo pipefail -s -- "$@"
}

if [ "${1:-}" = "show" ]; then
  run "$2" <<'SHOW'
{ diff "/v/prettier_orig/$1" "/v/kerbo_orig/$1" || true; } | head -n 80
SHOW
  exit 0
fi

run <<'MEASURE'
cargo build --profile parity --locked --bin kerbo 2>&1 | tail -n 1
kerbo="${KERBO}"
for version in orig crlf second; do
  rm -rf "/v/kerbo_${version}"
  cp -a "/v/${version}" "/v/kerbo_${version}"
  (cd "/v/kerbo_${version}" && "${kerbo}" fmt . >"/v/kerbo_${version}.log" 2>&1) || true
  sed -n 's#^kerbo: \(.*\):[0-9]*: .*quedó como estaba$#\1#p' "/v/kerbo_${version}.log" | sed 's#^\./##' | sort -u >"/v/untouched_${version}.txt"
  { diff -rq "/v/prettier_${version}" "/v/kerbo_${version}" || true; } |
    sed -n "s#^Files /v/prettier_${version}/\(.*\) and .* differ\$#\1#p" | sort >"/v/differ_${version}.txt"
  comm -23 "/v/differ_${version}.txt" "/v/untouched_${version}.txt" >"/v/diff_${version}.txt"
  total="$(find "/v/${version}" -type f | wc -l)"
  untouched="$(wc -l <"/v/untouched_${version}.txt")"
  echo "${version}: $((total - untouched)) formateados de ${total}; $(wc -l <"/v/diff_${version}.txt") distintos de Prettier; ${untouched} que kerbo deja como están"
done
echo "== motivos de lo que queda como está (orig)"
sed -n 's#^kerbo: .*:[0-9]*: \(.*\)$#\1#p' /v/kerbo_orig.log | sort | uniq -c | sort -rn | head -n 40
for version in orig crlf second; do
  echo "== distintos (${version})"
  head -n 40 "/v/diff_${version}.txt"
done
MEASURE
