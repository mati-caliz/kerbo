"""Lo que comparten los scripts de paridad contra ShellCheck: dónde están el corpus y la fuente de
ShellCheck, y el paso de las columnas de ShellCheck (en caracteres) a bytes, como las cuenta kerbo."""
import os

here = os.path.dirname(os.path.abspath(__file__))
parity = os.environ.get('KERBO_PARITY', os.path.join(here, '..', '..', '..', '.parity'))
corpus = os.environ.get('SHELL_CORPUS', os.path.join(parity, 'shell-corpus'))
shellcheck_source = os.path.join(parity, 'shellcheck-src', 'src', 'ShellCheck')


def byte_column_in(lines, line, column):
    text = lines[line - 1].decode('utf-8', 'replace') if line - 1 < len(lines) else ''
    return len(text[:column - 1].encode('utf-8')) + 1 + max(0, column - 1 - len(text))
