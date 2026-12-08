#!/usr/bin/env bash
# Corre tree-sitter-cli sobre grammars/tree-sitter-bash en un contenedor de node (trae gcc).
# Uso: scripts/parity/shell/grammar.sh generate
#      scripts/parity/shell/grammar.sh test   (el corpus de upstream, de .parity/grammar/ts-bash/test)
#      scripts/parity/shell/grammar.sh parse archivo.sh   (rutas relativas al repo, o -e 'texto')
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
exec "${here}/../tree-sitter-grammar.sh" tree-sitter-bash ts-bash 0.25.9 sh "$@"
