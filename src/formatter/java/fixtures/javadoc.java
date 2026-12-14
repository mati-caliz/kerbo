package j;

/**
 * Resumen de la clase.
 * Segunda línea que se une a la primera porque no hay línea en blanco entre las dos, y es larga.
 *
 * Párrafo nuevo sin etiqueta.
 * <p>Párrafo con etiqueta.
 * <ul>
 * <li>uno
 * <li>dos, que es un elemento bastante largo para obligar a partir la línea en algún lugar razonable
 * </ul>
 * <pre>{@code
 *     int x = 1;
 *     if (x) {
 *       y();
 *     }
 * }</pre>
 * <pre>
 *   texto   preformateado
 * </pre>
 * @param <T> el tipo
 * @author alguien
 * @see Object
 */
public class J<T> {
  /** Una línea. */
  int a;

  /**
   * Una línea que entra.
   */
  int b;

  /**
   * @return algo
   */
  int c() { return 0; }

  /** @hide */
  int d;

  /**
   * Con <a href="https://example.com/una/ruta/bastante/larga/para/que/no/entre">un enlace</a> y {@link Object#toString() texto del enlace}.
   * <table>
   *   <tr><td>a</td></tr>
   * </table>
   * <!-- comentario html -->
   * Fin.<br/>
   * <P>Otro párrafo.
   * <h2>Título</h2>
   * <blockquote>cita</blockquote>
   * {@code mapa.put(clave, valor)} y un @ suelto
   *
   * @throws IllegalStateException si el estado es inválido y la descripción sigue y sigue hasta pasar el ancho
   * @deprecated usar otra cosa
   */
  void e() {}

  /**
   *
   */
  int f;

  /***
   * No es javadoc.
   */
  int g;

  /**
   * <ul><li>sin cerrar
   */
  int h;
}
