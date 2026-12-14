package com.example.strings;

class Strings {
  void f() {
    String message = String.format("el valor de %s es %d y el de %s es %d, repetido para que sea bastante más largo que cien columnas", a, b, c, d);
    throw new IllegalStateException("Reference to field %s is ambiguous relative to %s; a matching field exists on two or more implemented interfaces.");
    String joined = "una cadena " + name + " concatenada con otra cadena que también es bastante larga para no entrar en la línea";
    String lines = "primera línea\nsegunda línea con un salto escapado\n" + "tercera línea que sigue siendo bastante larga para cortar en algún lado";
    String tabs = "con\ttabulaciones\tescapadas\ty\tmuchas\tpalabras\tseparadas\tpor\ttabulaciones\tpara\tpasar\tel\tancho";
    int length = "una cadena que es el objeto de una llamada y por eso no se parte aunque sea muy larga".length();
    call("x", "una cadena larga como segundo argumento de una llamada que ya está partida en varias líneas de verdad");
    String text = """
        un text block
          con sangría
        """;
    String flush =
"""
pegado
""";
    String closing = """
            cierra en la línea""";
  }
}
