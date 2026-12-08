use super::values::{Flow, Value};

const CLEAR: &str = "clear";

pub type Entries = Vec<(String, Value)>;

// Lo que hace un método sobre una lista o un mapa que se siguen, en un lenguaje: lo que devuelve, o
// nada si no se puede seguir.
// Un método llamado sobre un mapa que se sigue; `key` es la clave constante del primer argumento,
// como la entiende el lenguaje.
pub struct MapCall<'call> {
    pub method: &'call str,
    pub arguments: &'call [Value],
    pub key: Option<String>,
}

pub struct CollectionMethods {
    pub list: fn(&mut Vec<Value>, &str, &[Value]) -> Option<Value>,
    pub map: fn(&mut Entries, MapCall<'_>) -> Option<Value>,
    pub key: fn(Option<&Value>) -> Option<String>,
}

// Lo que devuelve una llamada sobre una lista o un mapa que se siguen, y cómo quedan: `clear()`
// los vacía en todos los lenguajes y para el resto cada uno dice qué hace cada método. Lo que no
// se puede seguir junta todos sus datos y deja de seguirse por posición.
pub fn followed_call(
    collection: &mut Value,
    method: &str,
    arguments: &[Value],
    methods: &CollectionMethods,
) -> Value {
    let clears = method == CLEAR && arguments.is_empty();
    let followed = match collection {
        Value::List(items) if clears => {
            items.clear();
            Some(Value::clean())
        }
        Value::Map(entries) if clears => {
            entries.clear();
            Some(Value::clean())
        }
        Value::List(items) => (methods.list)(items, method, arguments),
        Value::Map(entries) => (methods.map)(
            entries,
            MapCall {
                method,
                arguments,
                key: (methods.key)(arguments.first()),
            },
        ),
        Value::Constant(_) | Value::Data(_) => None,
    };
    followed.unwrap_or_else(|| {
        let flow = arguments
            .iter()
            .fold(collection.flow(), |flow, argument| flow.union(&argument.flow()));
        *collection = Value::Data(flow.clone());
        Value::Data(flow)
    })
}

// Agrega `item` al final de la lista.
pub fn appended(items: &mut Vec<Value>, item: &Value) -> Value {
    items.push(item.clone());
    Value::clean()
}

// Pone `item` en `index`, si se pudo saber.
pub fn inserted(items: &mut Vec<Value>, index: Option<usize>, item: &Value) -> Option<Value> {
    items.insert(index?, item.clone());
    Some(Value::clean())
}

pub fn position_of(entries: &[(String, Value)], wanted: &str) -> Option<usize> {
    entries.iter().position(|(existing, _)| existing == wanted)
}

pub fn value_at(entries: &[(String, Value)], wanted: &str) -> Option<Value> {
    position_of(entries, wanted)
        .and_then(|index| entries.get(index))
        .map(|(_, item)| item.clone())
}

// Lo que llevan todos los valores del mapa juntos.
pub fn all_entries(entries: &[(String, Value)]) -> Value {
    Value::Data(
        entries
            .iter()
            .fold(Flow::default(), |flow, (_, item)| flow.union(&item.flow())),
    )
}
