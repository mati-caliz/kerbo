use super::{deploy, dockerfile, eslint, go, java, python, security, shell, taint};
use crate::i18n::catalog::{RuleText, code_rule_texts};

const FILE_LENGTH: RuleText = RuleText::new(
    "El archivo supera el máximo de líneas",
    "partí el archivo por responsabilidad",
    "Un archivo largo mezcla responsabilidades: cuesta encontrar algo y cada cambio toca más de lo necesario.",
    "Mové cada grupo de funciones que cambian juntas a su propio módulo y dejá el original como fachada si hace falta.",
);
const FUNCTION_LENGTH: RuleText = RuleText::new(
    "La función supera el máximo de líneas",
    "extraé pasos a funciones con nombre propio",
    "Una función larga hace varias cosas: el nombre deja de describirla y los tests no pueden apuntar a cada parte.",
    "Cada bloque con un comentario que explica qué hace es una función esperando su nombre.",
);
const CYCLOMATIC_COMPLEXITY: RuleText = RuleText::new(
    "La función tiene demasiados caminos posibles",
    "reemplazá ramas por retornos tempranos, tablas o polimorfismo",
    "Cada if, case, && o || es un camino más: con muchos, ningún test los cubre todos.",
    "Un switch que elige una acción por tipo se vuelve un mapa de tipo a función.",
);
const COGNITIVE_COMPLEXITY: RuleText = RuleText::new(
    "La función es difícil de leer: demasiadas ramas anidadas",
    "aplaná el anidamiento con retornos tempranos y funciones auxiliares",
    "El anidamiento cuesta más que la cantidad de ramas: cada nivel es contexto que el lector tiene que sostener.",
    "if (valido) { ...todo... } se vuelve if (!valido) return; ...todo...",
);
const PARAMETER_COUNT: RuleText = RuleText::new(
    "La función recibe demasiados parámetros",
    "agrupá los parámetros que viajan juntos en un objeto",
    "Muchos parámetros posicionales se confunden de orden y anuncian que la función hace demasiado.",
    "crear(nombre, mail, edad, pais, plan) se vuelve crear(datos: NuevoUsuario).",
);
const SUPPRESSION_ADDED: RuleText = RuleText::new(
    "El cambio silencia una herramienta en vez de arreglar la causa",
    "arreglá la causa en vez de silenciar la herramienta",
    "Un eslint-disable, noqa, nolint o @SuppressWarnings nuevo esconde el problema en lugar de resolverlo.",
    "Si es un falso positivo comprobado, va como excepción en kerbo.toml con su reason, a la vista de todos.",
);
const TEST_DISABLED: RuleText = RuleText::new(
    "El cambio saltea o enfoca un test, y deja otros sin correr",
    "arreglá el test; no lo saltees ni lo enfoques",
    "Un skip deja de verificar el comportamiento; un only deja sin correr todos los demás tests del archivo.",
    "Si el test está mal, corregilo; si el comportamiento cambió, actualizá lo que verifica.",
);
const TEST_REMOVED: RuleText = RuleText::new(
    "El cambio borra tests",
    "restaurá los tests o justificá el borrado",
    "Borrar un test que falla hace pasar el gate sin arreglar nada.",
    "Si el código que probaba se fue, decilo en el commit; si no, el test vuelve.",
);
const NESTING_DEPTH: RuleText = RuleText::new(
    "Demasiados bloques anidados",
    "sacá el bloque interno a una función o invertí la condición con un retorno temprano",
    "Cada nivel de anidamiento es una condición más que el lector tiene que sostener para entender una línea.",
    "for (...) { if (ok) { ... } } se vuelve for (...) { if (!ok) continue; ... }",
);
const MAGIC_NUMBER: RuleText = RuleText::new(
    "Un número sin nombre en medio de la lógica",
    "dale nombre: una constante que diga qué es el número",
    "Un 86400 suelto obliga a adivinar qué representa y, cuando cambia, a buscar cada copia.",
    "if (edad >= 18) se vuelve const MAYORIA_DE_EDAD = 18; if (edad >= MAYORIA_DE_EDAD).",
);
const SHORT_NAME: RuleText = RuleText::new(
    "Un nombre demasiado corto o ambiguo para lo que abarca",
    "usá un nombre que diga qué guarda la variable",
    "Con una letra hay que leer todo el bloque para saber qué es, y l, O e I se confunden con 1 y 0.",
    "for (const p of pedidos) se vuelve for (const pedido of pedidos).",
);
const DUPLICATE_CODE: RuleText = RuleText::new(
    "Un bloque de código copiado y pegado en otro lugar",
    "extraé lo repetido a una función o un tipo compartido y llamalo desde los dos lugares",
    "Un bloque copiado se arregla en un lugar y queda roto en el otro: cada copia es un cambio que hay que acordarse de repetir.",
    "Dos servicios que validan igual un pedido pasan a usar el mismo validarPedido(pedido).",
);
const COMMENTED_CODE: RuleText = RuleText::new(
    "Código comentado en vez de borrado",
    "borrá el código comentado; si hace falta volver a él, está en el historial de git",
    "El código comentado no se compila ni se prueba: envejece en silencio y el lector no sabe si sigue valiendo.",
    "# total = sumar(pedidos) se borra; si era una alternativa, va al mensaje del commit.",
);
const TYPE_ESCAPE: RuleText = RuleText::new(
    "El cambio escapa del sistema de tipos",
    "tipá el valor; con datos externos, unknown y validación",
    "any y as unknown as apagan el compilador justo donde más falta hace.",
    "const datos: any = await res.json() se vuelve const datos = esquema.parse(await res.json()).",
);

const UNUSED_IMPORT: RuleText = RuleText::new(
    "Un import que no se usa",
    "borrá el import",
    "Un import sin usar hace creer que el archivo depende de algo que no usa y ensucia cada diff que toca la cabecera.",
    "import java.util.List; sin ningún List en el archivo se borra.",
);
const REDUNDANT_IMPORT: RuleText = RuleText::new(
    "Un import que sobra: repetido, de java.lang o del mismo paquete",
    "borrá el import repetido, el de java.lang o el del mismo paquete",
    "Las clases de java.lang y las del mismo paquete se ven sin importarlas, y repetir un import no agrega nada.",
    "import java.lang.String; se borra: String ya está a la vista.",
);
const STAR_IMPORT: RuleText = RuleText::new(
    "Un import con comodín que trae el paquete entero",
    "importá cada clase por su nombre",
    "Un import con comodín esconde de dónde sale cada nombre, y una clase nueva en el paquete puede chocar con otra que ya usás.",
    "import java.util.*; se vuelve import java.util.List; import java.util.Map;",
);
const REDUNDANT_MODIFIER: RuleText = RuleText::new(
    "Un modificador que ya está implícito",
    "borrá el modificador",
    "Repetir lo que el lenguaje ya asume (public en una interfaz, final en un método privado) es ruido y hace dudar si significa algo más.",
    "En una interfaz, public abstract void guardar(); se vuelve void guardar();",
);
const FINAL_PARAMETER: RuleText = RuleText::new(
    "Un parámetro que no es final",
    "marcá el parámetro como final",
    "Reasignar un parámetro pisa el valor con el que se llamó a la función y confunde al que lee el resto del cuerpo.",
    "void cobrar(Pedido pedido) se vuelve void cobrar(final Pedido pedido).",
);
const FINAL_CLASS: RuleText = RuleText::new(
    "Una clase que nadie puede heredar y no es final",
    "declará la clase como final",
    "Si sus constructores son privados nadie de afuera puede heredarla: final lo dice en la firma y lo hace cumplir el compilador.",
    "class Fechas { private Fechas() {} } se vuelve final class Fechas { private Fechas() {} }.",
);

code_rule_texts!();
