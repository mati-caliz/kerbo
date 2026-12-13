package com.example.calls;

/**
 * Javadoc de la clase,
 * que no se reformatea.
 */
public class Calls {
  // Comentario de línea antes de un campo.
  private static final Map<String, Integer> TABLE = ImmutableMap.of("first", 1, "second", 2, "third", 3, "fourth", 4, "fifth", 5);

  private static final int[][] GRID = {{1, 2, 3}, {4, 5, 6}, {7, 8, 9}, {10, 11, 12}, {13, 14, 15}, {16, 17, 18}};

  /* comentario de bloque */ private int count; // al final de la línea

  /** Javadoc de un método. */
  public String describe(String name, int value) {
    String message = String.format("el valor de %s es %d y el de %s es %d, repetido para que sea largo", name, value, name, value);
    String joined = "una cadena " + name + " concatenada con " + value + " y otra cadena más para que no entre en una línea";
    logger.atInfo().withCause(new IllegalStateException("algo")).log("mensaje de log %s con argumentos %d", name, value);
    return builder().setName(name).setValue(value).setDescription(message).setJoined(joined).setCount(count).build();
  }

  void calls(Foo foo) {
    foo.bar(/* first= */ 1, /* second= */ 2);
    foo.bar(1 /* uno */, 2);
    foo.bar(
        // comentario antes de un argumento
        1, 2);
    com.example.other.Helper.staticMethod(foo).instanceMethod().anotherOne().yetAnotherMethodCall().last();
    this.field.method().other();
    super.method(foo.a, foo.b);
    foo.verylongmethodname(argumentnumberone, argumentnumbertwo).anotherverylongmethodname(argumentnumberthree);
    java.util.Objects.requireNonNull(foo, "foo no puede ser nulo, y este mensaje es bastante largo también");
    assertThat(foo.getSomethingVeryLong().getSomethingElseVeryLong()).isEqualTo(expectedValueThatIsLong);
    int total = first.method(argument) + second.method(argument) + third.method(argument) + fourth.method(argument);
  }

  void attempts() throws Exception {
    try (InputStream in = open("archivo"); OutputStream out = create("otro archivo con un nombre largo")) {
      copy(in, out);
    } catch (IOException e) {
      // nada
    } finally {
      close();
    }
    try {
      run();
    } catch (RuntimeException e) {
      throw e;
    }
    try (Resource resource = acquire()) {
    }
    try {
    } finally {
    }
  }

  /*
   * Comentario de bloque
   * de varias líneas.
   */
  void blocks() {
    int x = 1; /* después */
    /* antes */ int y = 2;
    //sin espacio después de las barras
    // un comentario de línea muy largo que pasa del ancho máximo de cien columnas y que gjf parte en dos líneas
          /*
       * estrellas
         * desalineadas
       */
    int z = 3;
    //noinspection unchecked
    // MOE: begin_strip
    // último comentario
  }
}
