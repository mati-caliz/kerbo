"""kerbo (out/<repo>.json) contra squawk sobre el SQL que ActiveRecord manda al correr cada migración
(.parity/rails/<repo>/squawk.json), en las migraciones que reference.rb pudo correr.

Una migración se nombra por su versión y su nombre (`20240101000000_crea_usuarios`).
"""
import pathlib
import re
import sys

sys.path.insert(0, str(pathlib.Path(__file__).resolve().parent.parent))

from squawk_migrations import PARITY, Migrations, command_line, compare_migrations

MIGRATIONS_DIRECTORY = "migrate"
MIGRATION_NAME = re.compile(r"\A\d+_[_a-z0-9]*")
NAME_WIDTH = 60


def converted_migrations(repo):
    return {path.stem for path in (PARITY / "rails" / repo).glob("*.sql")}


def migration_name(file_name):
    match = MIGRATION_NAME.match(file_name)
    return match.group() if match else file_name


def kerbo_migration(path):
    return migration_name(path.name) if path.parent.name == MIGRATIONS_DIRECTORY else None


def compare(repo):
    migrations = Migrations(converted_migrations(repo), lambda file: pathlib.PurePosixPath(file).stem, kerbo_migration)
    compare_migrations("rails", repo, migrations, NAME_WIDTH)


if __name__ == "__main__":
    command_line(lambda repo: f"{repo}/db/migrate", compare)
