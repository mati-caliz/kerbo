"""kerbo (out/<repo>.json) contra squawk sobre el SQL de `sqlmigrate` (.parity/django/<repo>/squawk.json).

Las migraciones se nombran por el label de su app (el de apps.py, como en sqlmigrate), no por su carpeta,
y sólo cuentan las de apps del corpus: las de paquetes instalados, como auth en sentry, kerbo no las ve.
"""
import pathlib
import re
import sys

sys.path.insert(0, str(pathlib.Path(__file__).resolve().parent.parent))

from squawk_migrations import PARITY, Migrations, command_line, compare_migrations

APPS_ROOTS = {
    "django": "django/django/contrib",
    "casos-django": "casos-django",
    "saleor": "saleor/saleor",
    "zulip": "zulip",
    "wagtail": "wagtail",
    "sentry": "sentry/src",
}
MIGRATIONS_DIRECTORY = "migrations"
LABEL = re.compile(r"""^\s*label\s*=\s*["']([^"']+)["']""", re.MULTILINE)
NAME_WIDTH = 45


def label(repo, app_directory):
    config = PARITY / "corpus" / APPS_ROOTS[repo] / app_directory / "apps.py"
    found = LABEL.search(config.read_text(encoding="utf-8")) if config.exists() else None
    return found.group(1) if found else app_directory.name


def corpus_apps(repo):
    root = PARITY / "corpus" / APPS_ROOTS[repo]
    return {label(repo, path.parent.relative_to(root)) for path in root.rglob(MIGRATIONS_DIRECTORY) if path.is_dir()}


def converted_migrations(repo):
    root = PARITY / "django" / repo
    apps = corpus_apps(repo)
    return {f"{path.parent.name}/{path.stem}" for path in root.glob("*/*.sql") if path.parent.name in apps}


def referenced_migration(file):
    app, name = file.split("/")
    return f"{app}/{pathlib.PurePosixPath(name).stem}"


def compare(repo):
    prefix = APPS_ROOTS[repo] + "/"

    def kerbo_migration(path):
        relative = pathlib.PurePosixPath(str(path).removeprefix(prefix))
        if relative.parent.name != MIGRATIONS_DIRECTORY:
            return None
        return f"{label(repo, relative.parent.parent)}/{relative.stem}"

    compare_migrations("django", repo, Migrations(converted_migrations(repo), referenced_migration, kerbo_migration), NAME_WIDTH)


if __name__ == "__main__":
    command_line(lambda repo: APPS_ROOTS[repo], compare)
