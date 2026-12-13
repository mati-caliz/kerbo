package com.example.modifiers;

final public class Modifiers {
  static public final int A = 1;
  final static private int B = 2;
  synchronized public static void f() {}
  abstract static protected class Inner {}
  public /* comentario */ static final int C = 3;
  public
  static
  final int D = 4;
  native public void g();
  final @Deprecated static int E = 5;
  public static final int F = 6;
  transient volatile private int g;
  strictfp public static void h() {}
  sealed abstract static class S permits T {}
  static non-sealed class T extends S {}
  interface I { default public void m() {} }
}
