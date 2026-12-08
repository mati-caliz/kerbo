"""Lectura y escritura de archivos del repo de kerbo para los scripts que suman reglas (go/register.py,
shell/register.py): rutas relativas a la raíz y siempre con saltos de línea \\n."""
import pathlib

ROOT = pathlib.Path(__file__).resolve().parent.parent.parent


def exists(path):
    return (ROOT / path).exists()


def read(path):
    with (ROOT / path).open(encoding="utf-8", newline="") as source:
        return source.read()


def write(path, text):
    full = ROOT / path
    full.parent.mkdir(parents=True, exist_ok=True)
    with full.open("w", encoding="utf-8", newline="\n") as target:
        target.write(text)
