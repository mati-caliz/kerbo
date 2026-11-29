def solo_puntos(valores=[]):
    ...


def solo_pass(valores={}):
    pass


def solo_docstring(valores=[]):
    """Nada más que la documentación."""


def en_la_misma_linea(valores=[]): return valores


def con_preambulo(valores=[]):
    """Documentación."""
    import os
    from sys import path
    return os, path, valores


def preambulo_al_final(valores=set()):
    """Documentación."""
    import os