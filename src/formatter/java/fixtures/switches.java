package com.example.switches;

class Switches {
  int f(int x, Object o) {
    switch (x) {
      case 1:
      case 2:
        foo();
        break;

      case 3: {
        bar();
      }
      default:
        // nada
    }
    switch (x) {}
    int y = switch (x) {
      case 1, 2 -> 3;
      case 4 -> { yield 4; }
      case 5 -> {}
      default -> throw new IllegalStateException("valor inesperado para el switch: " + x + " y más texto");
    };
    String s = switch (o) {
      case null, default -> "nada";
      case String text when text.isEmpty() -> "vacía";
      case String text when text.length() > 10 && text.startsWith("una cadena muy larga para cortar") -> "larga";
      case Point(int a, int b) -> "punto";
      case Integer i -> {
        yield "entero";
      }
    };
    switch (o) {
      case String text -> foo(text);
      case Integer i -> {
        bar(i);
      }
      default -> {}
    }
    return switch (x) { case 1 -> 1; default -> 0; };
  }
}
