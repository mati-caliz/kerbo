/** El módulo. */
@Deprecated
open module com.example.app {
  requires static transitive java.base;
  requires a;
  exports com.example.api;
  exports com.example.internal to com.a, com.b;
  opens com.x to y;

  uses com.example.Service;
  provides com.example.Service with com.example.Impl, com.example.Other;
}
