#!/usr/bin/env bash
# Saca la referencia de las migraciones de Rails de un repo del corpus: el SQL que ActiveRecord manda a
# Postgres al correr cada migración de db/migrate (reference.rb) y lo que squawk marca sobre él. Deja
# .parity/rails/<repo>/<migración>.sql, errores.txt y squawk.json.
#
#   scripts/parity/rails/reference.sh chatwoot
set -euo pipefail

readonly CPUS=2
readonly MEMORY_LIMIT="4g"
readonly RUBY_IMAGE="ruby:3.4-slim"
readonly PYTHON_IMAGE="python:3.12-slim"
readonly POSTGRES_IMAGE="pgvector/pgvector:pg16"
ACTIVERECORD_VERSION="$(python "$(dirname "$0")/../versions.py" version activerecord)"
SQUAWK_VERSION="$(python "$(dirname "$0")/../versions.py" version squawk)"
readonly ACTIVERECORD_VERSION SQUAWK_VERSION
repo="$1"
here="$(cd "$(dirname "$0")" && pwd)"
parity="$(cd "${KERBO_PARITY:-${here}/../../../.parity}" && pwd)"
out="${parity}/rails/${repo}"
network="kerbo-rails-${repo}"
database="kerbo-rails-db-${repo}"
rm -rf "${out}"
mkdir -p "${out}"
# shellcheck source=scripts/parity/reference_database.sh
source "${here}/../reference_database.sh"
start_reference_database "${network}" "${database}" "${POSTGRES_IMAGE}"
run_reference "${CPUS}" "${MEMORY_LIMIT}" "${parity}/corpus/${repo}" "${out}" "${here}" -v kerbo-rails-gems:/usr/local/bundle \
  -e DATABASE_HOST="${database}" "${RUBY_IMAGE}" bash -euo pipefail -c "
    if ! gem list -i activerecord -v '${ACTIVERECORD_VERSION}' >/dev/null; then
      apt-get update -qq >/dev/null && apt-get install -y -qq build-essential libpq-dev >/dev/null
      gem install -N activerecord -v '${ACTIVERECORD_VERSION}' >/dev/null && gem install -N pg >/dev/null
    fi
    for attempt in 1 2 3 4 5 6 7 8 9 10; do ruby -rsocket -e 'TCPSocket.new(\"${database}\", 5432)' 2>/dev/null && break; sleep 2; done
    sleep 2
    ruby /harness/reference.rb"
out_path="$(cd "${out}" && pwd -W)"
MSYS_NO_PATHCONV=1 docker run --rm --cpus=1 -m 1g -v "${out_path}:/out" -v kerbo-django-pip:/root/.cache/pip \
  "${PYTHON_IMAGE}" bash -euo pipefail -c "
    pip install -q 'squawk-cli==${SQUAWK_VERSION}' >/dev/null 2>&1
    squawk --reporter json /out/*.sql > /out/squawk.json || true
    python -c 'import json; print(len(json.load(open(\"/out/squawk.json\"))), \"avisos de squawk\")'"
