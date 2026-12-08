#!/usr/bin/env bash
# Corre tree-sitter-cli sobre grammars/tree-sitter-go en un contenedor de node (trae gcc).
# Uso: scripts/parity/go/grammar.sh generate
#      scripts/parity/go/grammar.sh test   (el corpus de upstream, de .parity/grammar/tree-sitter-go/test)
#      scripts/parity/go/grammar.sh parse archivo.go   (rutas relativas al repo, o -e 'texto')
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
exec "${here}/../tree-sitter-grammar.sh" tree-sitter-go tree-sitter-go 0.25.8 go "$@"
