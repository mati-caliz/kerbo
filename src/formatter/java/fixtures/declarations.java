///usr/bin/env jbang "$0" "$@" ; exit $?
package com.example.declarations;

@Deprecated
public enum Color implements Supplier<String>, Comparable<Color> {
  @SerializedName("red") RED("rojo") {
    @Override
    public String get() { return "r"; }
  },

  GREEN("verde"), BLUE("azul", 3),
  ;

  @VisibleForTesting() static final double FPP = 0.001;

  ///markdown javadoc
  ///que no se toca y es muy largo, tan largo que pasaría del ancho máximo de cien columnas sin duda
  private final String label;

  ///otro comentario que no es javadoc
  // y uno normal

  /// javadoc de método
  Color(String label) { this.label = label; }
  Color(String label, int weight) { this(label); }
}

enum Empty {}

enum OnlySemicolon { ; }

enum Simple { A, B, C }

enum Trailing { A, B, }

enum WithMembers {
  ONE, TWO;
  static final int COUNT = 2;
  int value() { return ordinal(); }
}

enum NoConstants {
  ;
  void f() {}
}

@Retention(RUNTIME)
@interface Marker {}

public @interface Config {
  String value() default "";
  String[] names() default {};
  int[] numbers() default {1, 2, 3};
  Class<?> type() default Object.class;
  int COUNT = 3;
  enum Mode { ON, OFF }
}

record Point(int x, int y) {}

public record Pair<A, B>(@Nullable A first, B second) implements Serializable {
  public Pair {
    requireNonNull(second);
  }

  static <A, B> Pair<A, B> of(A first, B second) { return new Pair<>(first, second); }
}

record Many(String... values) implements Comparable<Many>, Serializable {
  public int compareTo(Many other) { return 0; }
}

record VeryLongRecordName(String firstComponentName, String secondComponentName, int thirdOne) {}
