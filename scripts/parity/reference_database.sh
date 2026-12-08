#!/usr/bin/env bash
# Se carga con `source` desde los reference.sh de las migraciones: levanta la Postgres descartable de la
# referencia en su propia red y la borra al salir del script que la cargó.
# Uso: start_reference_database <red> <contenedor> <imagen>
#      run_reference <cpus> <memoria> <repo del corpus> <salida> <harness> <opciones de docker run>...
start_reference_database() {
  local image="$3"
  reference_network="$1"
  reference_database="$2"
  docker network create "${reference_network}" >/dev/null 2>&1 || true
  docker rm -f "${reference_database}" >/dev/null 2>&1 || true
  docker run -d --rm --name "${reference_database}" --network "${reference_network}" --cpus=1 -m 1g \
    -e POSTGRES_PASSWORD=kerbo -e POSTGRES_DB=kerbo "${image}" >/dev/null
  trap 'docker rm -f "${reference_database}" >/dev/null 2>&1 || true' EXIT
}

# Corre la referencia en la red de la base que levantó start_reference_database, con el repo del
# corpus, la salida y el harness montados.
run_reference() {
  local cpus="$1" memory="$2" corpus="$3" out="$4" harness="$5"
  shift 5
  local corpus_path out_path harness_path
  corpus_path="$(cd "${corpus}" && pwd -W)"
  out_path="$(cd "${out}" && pwd -W)"
  harness_path="$(cd "${harness}" && pwd -W)"
  MSYS_NO_PATHCONV=1 docker run --rm --network "${reference_network}" --cpus="${cpus}" -m "${memory}" \
    -v "${corpus_path}:/repo:ro" -v "${out_path}:/out" -v "${harness_path}:/harness:ro" "$@"
}
