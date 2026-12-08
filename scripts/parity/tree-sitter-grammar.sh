#!/usr/bin/env bash
# Corre tree-sitter-cli sobre una gramática de grammars/ en un contenedor de node (trae gcc). Lo usan
# los grammar.sh de cada lenguaje, que fijan la gramática, su corpus de upstream y la versión del CLI.
# Uso: tree-sitter-grammar.sh <gramática> <corpus de .parity> <versión del CLI> <extensión> generate
#      ... test   (el corpus de upstream; TAIL fija cuántas líneas del final se muestran)
#      ... parse archivo   (rutas relativas al repo, o -e 'texto')
set -euo pipefail
readonly DEFAULT_TAIL=15
grammar="${1}" upstream="${2}" cli="tree-sitter-cli@${3}" extension="${4}"
shift 4
here="$(cd "$(dirname "${0}")" && pwd)"
repo="$(cd "${here}/../.." && pwd -W)"
MSYS_NO_PATHCONV=1 docker run --rm -i -m 4g --cpus=4 -v "${repo}:/src" -w "/src/grammars/${grammar}" \
  -v "${repo}/.parity/grammar/${upstream}/test:/upstream-test:ro" -v kerbo-tree-sitter-npm:/root/.npm -v kerbo-tree-sitter-cache:/root/.cache \
  -e DEBUG -e TAIL="${TAIL:-${DEFAULT_TAIL}}" -e CLI="${cli}" -e INPUT="/tmp/input.${extension}" node:22-bookworm bash -euo pipefail -c '
    command="$1"
    shift
    case "$command" in
      generate) npx -y "$CLI" generate ;;
      test)
        rm -rf /tmp/grammar && cp -r . /tmp/grammar && cp -r /upstream-test /tmp/grammar/test
        cd /tmp/grammar && npx -y "$CLI" test 2>&1 | tail -"$TAIL" ;;
      parse)
        if [ "${1:-}" = "-e" ]; then
          printf "%s" "$2" > "$INPUT"
          npx -y "$CLI" parse ${DEBUG:+-d=normal} "$INPUT" || true
        else
          for file in "$@"; do npx -y "$CLI" parse "/src/$file" || true; done
        fi ;;
      *) echo "uso: generate | test | parse archivo..." >&2; exit 2 ;;
    esac' bash "$@"
