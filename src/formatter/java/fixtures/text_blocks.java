package com.example.text;

class TextBlocks {
  String indented = """
      una línea
        sangrada
      """;

  String flush =
"""
pegado a la columna cero
""";

  String closing = """
      cierra en la misma línea""";

  void f() {
    call("""
        argumento
        """, other);
    String inner = """
        con "comillas" y \
        continuación
        """;
  }
}
