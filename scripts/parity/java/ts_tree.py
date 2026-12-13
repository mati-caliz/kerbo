"""Imprime el árbol de tree-sitter-java de un archivo (o de stdin), para portar el visitor de gjf.

uso: .parity/ts-venv/Scripts/python scripts/parity/java/ts_tree.py [archivo]
"""

import sys

import tree_sitter_java
from tree_sitter import Language, Parser


def show(node, source: bytes, depth: int) -> None:
    field_text = ""
    text = source[node.start_byte : node.end_byte].decode("utf-8", "replace")
    leaf = text if node.child_count == 0 else ""
    print(f"{'  ' * depth}{field_text}{node.type} {leaf!r}" if leaf else f"{'  ' * depth}{node.type}")
    for index, child in enumerate(node.children):
        name = node.field_name_for_child(index)
        if name:
            print(f"{'  ' * (depth + 1)}[{name}]")
        show(child, source, depth + 1)


def main() -> None:
    source = open(sys.argv[1], "rb").read() if len(sys.argv) > 1 else sys.stdin.buffer.read()
    parser = Parser(Language(tree_sitter_java.language()))
    show(parser.parse(source).root_node, source, 0)


main()
