use crate::lint::taint::collections::Entries;
use crate::lint::taint::collections::{
    CollectionMethods, MapCall, appended, inserted, position_of, value_at,
};
use crate::lint::taint::{Literal, Value};

pub const COLLECTION_METHODS: CollectionMethods = CollectionMethods {
    list: list_call,
    map: map_call,
    key: constant_key,
};
const LIST_TYPES: &[&str] = &["ArrayList", "LinkedList", "Vector", "CopyOnWriteArrayList"];
const MAP_TYPES: &[&str] = &[
    "HashMap",
    "LinkedHashMap",
    "TreeMap",
    "Hashtable",
    "ConcurrentHashMap",
];

// Una lista o un mapa vacíos recién creados, que se siguen posición por posición o clave por clave.
pub fn empty_collection(created: &str) -> Option<Value> {
    if LIST_TYPES.contains(&created) {
        Some(Value::List(Vec::new()))
    } else if MAP_TYPES.contains(&created) {
        Some(Value::Map(Vec::new()))
    } else {
        None
    }
}

fn constant_index(argument: Option<&Value>, limit: usize) -> Option<usize> {
    match argument?.literal()? {
        Literal::Integer(number) => usize::try_from(*number).ok().filter(|index| *index < limit),
        Literal::Text(_) | Literal::Character(_) | Literal::Boolean(_) => None,
    }
}

fn constant_key(argument: Option<&Value>) -> Option<String> {
    if let Literal::Text(key) = argument?.literal()? {
        Some(key.clone())
    } else {
        None
    }
}

fn list_call(items: &mut Vec<Value>, method: &str, arguments: &[Value]) -> Option<Value> {
    match (method, arguments) {
        ("add", [item]) => Some(appended(items, item)),
        ("add", [_, item]) => inserted(
            items,
            constant_index(arguments.first(), items.len().saturating_add(1)),
            item,
        ),
        ("get", [_]) => Some(
            items
                .get(constant_index(arguments.first(), items.len())?)?
                .clone(),
        ),
        ("set", [_, item]) => {
            let index = constant_index(arguments.first(), items.len())?;
            let previous = std::mem::replace(items.get_mut(index)?, item.clone());
            Some(previous)
        }
        ("remove", [_]) => {
            let index = constant_index(arguments.first(), items.len())?;
            Some(items.remove(index))
        }
        ("size", []) => i64::try_from(items.len())
            .ok()
            .map(|size| Value::Constant(Literal::Integer(size))),
        ("isEmpty", []) => Some(Value::Constant(Literal::Boolean(items.is_empty()))),
        _ => None,
    }
}

fn map_call(entries: &mut Entries, call: MapCall<'_>) -> Option<Value> {
    match (call.method, call.arguments) {
        ("put", [_, item]) => {
            let wanted = call.key?;
            let previous = position_of(entries, &wanted)
                .and_then(|index| entries.get_mut(index))
                .map(|(_, existing)| std::mem::replace(existing, item.clone()));
            if previous.is_none() {
                entries.push((wanted, item.clone()));
            }
            Some(previous.unwrap_or_else(Value::clean))
        }
        ("get", [_]) => Some(value_at(entries, &call.key?).unwrap_or_else(Value::clean)),
        ("getOrDefault", [_, fallback]) => {
            Some(value_at(entries, &call.key?).unwrap_or_else(|| fallback.clone()))
        }
        ("remove", [_]) => {
            let index = position_of(entries, &call.key?)?;
            Some(entries.remove(index).1)
        }
        ("containsKey", [_]) => Some(Value::clean()),
        _ => None,
    }
}
