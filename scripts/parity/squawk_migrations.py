"""Lo común de comparar kerbo contra squawk sobre las migraciones de un framework (django, rails).

Cada framework dice cómo se llama una migración en el JSON de squawk y en el de kerbo; la comparación
es por migración, regla y cantidad de avisos, sólo en las migraciones que se pudieron convertir a SQL
(las que fallan quedan en errores.txt y no tienen referencia): squawk marca líneas del SQL generado y
kerbo las del código que lo genera, así que la línea no se puede cruzar.

Los compare.py de cada framework se usan así:
    python compare.py <repo>                compara
    python compare.py --apps-root <repo>    imprime la carpeta de migraciones del repo en el corpus
"""
import collections
import dataclasses
import json
import os
import pathlib
import sys
from collections.abc import Callable

PARITY_SCRIPTS = pathlib.Path(__file__).resolve().parent
REPO = PARITY_SCRIPTS.parent.parent
PARITY = pathlib.Path(os.environ.get("KERBO_PARITY", REPO / ".parity"))
REFERENCE_PREFIX = "/out/"


@dataclasses.dataclass(frozen=True)
class Migrations:
    converted: set[str]
    referenced: Callable[[str], str]
    of_kerbo_path: Callable[[pathlib.PurePosixPath], str | None]


def reference(framework, repo, migration_of):
    counts = collections.Counter()
    for warning in json.loads((PARITY / framework / repo / "squawk.json").read_text(encoding="utf-8")):
        counts[(migration_of(warning["file"].removeprefix(REFERENCE_PREFIX)), warning["rule_name"])] += 1
    return counts


def kerbo(results, rules, migration_of):
    counts = collections.Counter()
    for finding in json.loads(results.read_text(encoding="utf-8")):
        migration = migration_of(pathlib.PurePosixPath(finding["path"].removeprefix("./")))
        if finding["rule"] in rules and migration is not None:
            counts[(migration, finding["rule"])] += 1
    return counts


def migration_rules():
    source = (REPO / "src" / "rules" / "families.rs").read_text(encoding="utf-8")
    block = source.split("rule_family!(MigrationRule {", 1)[1].split("});", 1)[0]
    return {line.split('"')[1] for line in block.splitlines() if '"' in line}


def report(expected, converted, found_with_rules, width):
    expected = collections.Counter({key: count for key, count in expected.items() if key[0] in converted})
    found = found_with_rules({rule for _, rule in expected} | migration_rules())
    found = collections.Counter({key: count for key, count in found.items() if key[0] in converted})
    differences = sorted(key for key in expected.keys() | found.keys() if expected[key] != found[key])
    for migration, rule in differences:
        print(f"{migration:{width}} {rule:40} squawk {expected[(migration, rule)]:3} kerbo {found[(migration, rule)]:3}")
    matched = sum(min(expected[key], found[key]) for key in expected.keys() | found.keys())
    print(f"squawk {sum(expected.values())}, kerbo {sum(found.values())}, coinciden {matched}, diferencias {len(differences)}")


def compare_migrations(framework, repo, migrations, width):
    report(
        reference(framework, repo, migrations.referenced),
        migrations.converted,
        lambda rules: kerbo(PARITY_SCRIPTS / framework / "out" / f"{repo}.json", rules, migrations.of_kerbo_path),
        width,
    )


def command_line(apps_root, compare):
    if sys.argv[1] == "--apps-root":
        print(apps_root(sys.argv[2]))
        return
    compare(sys.argv[1])
