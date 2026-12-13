package a.b;
import static org.junit.Assert.assertEquals;
import static org.junit.Assert.assertTrue;
import java.util.Map; // comentario
import java.lang.String;
import a.b.Same;
import com.z.Z;
import java.util.*;
import com.a.A;   import com.b.B;
import com.c.InJavadoc;
import com.d.InLink;
import com.e.Param;
import com.f.Qualified;
import com.g.Throws;
import com.h.Annotation;
import com.i.Generic;
import com.j.Field;
import com.k.Method;
import com.l.Reference;
import com.m.Label;
import com.n.Unused;
import com.o.Split;
import com.a.A;

/** Comentario de la clase. */
@Annotation
public class A<T extends Generic> {
  /**
   * {@link InLink#foo(Param, int)} y {@linkplain Qualified.Inner texto}, con un enlace partido en
   * dos líneas: {@link Split}.
   */
  void f(Map<Z, B> m) { assertEquals(1, 2); Runnable r = Reference::method; this.Field = 1; }

  /**
   * @see InJavadoc
   */
  int x;

  /**
   * @throws Throws si falla
   */
  void g() { Label: for (;;) { break Label; } obj.Method(); }
}
