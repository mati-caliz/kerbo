#!/usr/bin/env bash
# Mide las migraciones de Django contra la referencia de reference.sh (ver migration_corpus.sh).
# Uso: scripts/parity/django/corpus.sh [--skip-kerbo] [repo]
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
exec "${here}/../migration_corpus.sh" "${here}" django python "$@"
