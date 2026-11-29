use crate::lint::taint::{Flow, Literal, Value};

const CONFIG_SEPARATOR: char = '\u{1f}';

fn constant_index(argument: Option<&Value>, length: usize) -> Option<usize> {
    let Some(Literal::Integer(number)) = argument?.literal() else {
        return None;
    };
    let length = i64::try_from(length).ok()?;
    let position = if *number < 0 { length + number } else { *number };
    usize::try_from(position).ok()
}

// `list.insert` de Python: un índice negativo cuenta desde el final, y uno fuera de la lista va al borde.
fn insert_position(argument: Option<&Value>, length: usize) -> Option<usize> {
    let Some(Literal::Integer(number)) = argument?.literal() else {
        return None;
    };
    let signed_length = i64::try_from(length).ok()?;
    let position = if *number < 0 {
        signed_length + number
    } else {
        *number
    };
    Some(usize::try_from(position.max(0)).ok()?.min(length))
}

fn constant_key(argument: Option<&Value>) -> Option<String> {
    match argument?.literal()? {
        Literal::Text(key) => Some(key.clone()),
        Literal::Integer(number) => Some(number.to_string()),
        Literal::Character(_) | Literal::Boolean(_) => None,
    }
}

fn everything(collection: &Value, arguments: &[Value]) -> Flow {
    arguments
        .iter()
        .fold(collection.flow(), |flow, argument| flow.union(&argument.flow()))
}

// Lo que devuelve una llamada sobre una lista o un diccionario que se siguen, y cómo quedan. Lo
// que no se puede seguir junta todos sus datos y deja de seguirse por posición.
pub fn collection_call(collection: &mut Value, method: &str, arguments: &[Value]) -> Value {
    let followed = match collection {
        Value::List(items) => list_call(items, method, arguments),
        Value::Map(entries) => map_call(entries, method, arguments),
        Value::Constant(_) | Value::Data(_) => None,
    };
    followed.unwrap_or_else(|| {
        let flow = everything(collection, arguments);
        *collection = Value::Data(flow.clone());
        Value::Data(flow)
    })
}

fn list_call(items: &mut Vec<Value>, method: &str, arguments: &[Value]) -> Option<Value> {
    match (method, arguments) {
        ("append", [item]) => {
            items.push(item.clone());
            Some(Value::clean())
        }
        ("insert", [_, item]) => {
            let index = insert_position(arguments.first(), items.len())?;
            items.insert(index, item.clone());
            Some(Value::clean())
        }
        ("pop", []) => items.pop(),
        ("pop", [_]) => {
            let index =
                constant_index(arguments.first(), items.len()).filter(|index| *index < items.len())?;
            Some(items.remove(index))
        }
        ("clear", []) => {
            items.clear();
            Some(Value::clean())
        }
        _ => None,
    }
}

fn map_call(entries: &mut Vec<(String, Value)>, method: &str, arguments: &[Value]) -> Option<Value> {
    let key = constant_key(arguments.first());
    match (method, arguments) {
        ("get", [_]) => Some(value_at(entries, &key?).unwrap_or_else(Value::clean)),
        ("get", [_, fallback]) => Some(value_at(entries, &key?).unwrap_or_else(|| fallback.clone())),
        ("pop", [_]) => {
            let index = position_of(entries, &key?)?;
            Some(entries.remove(index).1)
        }
        ("clear", []) => {
            entries.clear();
            Some(Value::clean())
        }
        ("keys" | "__contains__", _) => Some(Value::clean()),
        _ => None,
    }
}

fn position_of(entries: &[(String, Value)], wanted: &str) -> Option<usize> {
    entries.iter().position(|(existing, _)| existing == wanted)
}

fn value_at(entries: &[(String, Value)], wanted: &str) -> Option<Value> {
    position_of(entries, wanted)
        .and_then(|index| entries.get(index))
        .map(|(_, item)| item.clone())
}

// Un `ConfigParser` se sigue como un diccionario con la sección y la opción como clave.
pub fn config_call(entries: &mut Vec<(String, Value)>, method: &str, arguments: &[Value]) -> Value {
    let key = match (constant_key(arguments.first()), constant_key(arguments.get(1))) {
        (Some(section), Some(option)) => Some(format!("{section}{CONFIG_SEPARATOR}{option}")),
        _ => None,
    };
    match (method, arguments, key) {
        ("set", [_, _, value], Some(key)) => {
            match position_of(entries, &key).and_then(|position| entries.get_mut(position)) {
                Some((_, slot)) => *slot = value.clone(),
                None => entries.push((key, value.clone())),
            }
            Value::clean()
        }
        ("get", [_, _, ..], Some(key)) => value_at(entries, &key).unwrap_or_else(Value::clean),
        _ => Value::Data(
            entries
                .iter()
                .fold(Flow::default(), |flow, (_, item)| flow.union(&item.flow())),
        ),
    }
}

// `coleccion[indice]`: el elemento si la posición o la clave son constantes, si no, todo junto. Un
// texto constante con un índice constante da el carácter, como `"ABC"[1]`.
pub fn subscript(collection: &Value, index: &Value) -> Value {
    match collection {
        Value::List(items) => constant_index(Some(index), items.len())
            .and_then(|position| items.get(position))
            .cloned()
            .unwrap_or_else(|| Value::Data(collection.flow())),
        Value::Map(entries) => constant_key(Some(index))
            .and_then(|key| value_at(entries, &key))
            .unwrap_or_else(|| Value::Data(collection.flow())),
        Value::Constant(Literal::Text(written)) => {
            let characters: Vec<char> = written.chars().collect();
            constant_index(Some(index), characters.len())
                .and_then(|position| characters.get(position))
                .map_or_else(Value::clean, |character| {
                    Value::Constant(Literal::Text(character.to_string()))
                })
        }
        Value::Constant(_) | Value::Data(_) => Value::Data(collection.flow()),
    }
}

// `coleccion[indice] = valor`: con posición o clave constante se reemplaza; si no, se junta todo.
pub fn assign_subscript(collection: &mut Value, index: &Value, assigned: Value) {
    match collection {
        Value::List(items) => {
            if let Some(slot) =
                constant_index(Some(index), items.len()).and_then(|position| items.get_mut(position))
            {
                *slot = assigned;
                return;
            }
        }
        Value::Map(entries) => {
            if let Some(key) = constant_key(Some(index)) {
                match position_of(entries, &key).and_then(|position| entries.get_mut(position)) {
                    Some((_, slot)) => *slot = assigned,
                    None => entries.push((key, assigned)),
                }
                return;
            }
        }
        Value::Constant(_) | Value::Data(_) => {}
    }
    *collection = Value::Data(collection.flow().union(&assigned.flow()));
}

#[cfg(test)]
mod tests {
    use super::{assign_subscript, collection_call, config_call, subscript};
    use crate::lint::taint::{Atom, Flow, Literal, Value};

    fn tainted() -> Value {
        Value::Data(Flow::of(Atom::Source))
    }

    fn parameter(position: usize) -> Value {
        Value::Data(Flow::of(Atom::Parameter(position)))
    }

    fn integer(number: i64) -> Value {
        Value::Constant(Literal::Integer(number))
    }

    fn text(written: &str) -> Value {
        Value::Constant(Literal::Text(written.to_owned()))
    }

    #[test]
    fn a_list_follows_insert_pop_and_clear_by_position() {
        let mut list = Value::List(vec![Value::clean()]);
        assert_eq!(
            collection_call(&mut list, "insert", &[integer(0), tainted()]),
            Value::clean()
        );
        assert_eq!(
            collection_call(&mut list, "insert", &[integer(-1), parameter(1)]),
            Value::clean()
        );
        assert_eq!(list, Value::List(vec![tainted(), parameter(1), Value::clean()]));
        assert_eq!(
            collection_call(&mut list, "insert", &[integer(-9), parameter(2)]),
            Value::clean()
        );
        assert_eq!(
            collection_call(&mut list, "insert", &[integer(9), parameter(3)]),
            Value::clean()
        );
        assert_eq!(
            list,
            Value::List(vec![
                parameter(2),
                tainted(),
                parameter(1),
                Value::clean(),
                parameter(3)
            ])
        );
        assert_eq!(collection_call(&mut list, "pop", &[integer(0)]), parameter(2));
        assert_eq!(collection_call(&mut list, "pop", &[]), parameter(3));
        assert_eq!(collection_call(&mut list, "pop", &[integer(-1)]), Value::clean());
        assert_eq!(collection_call(&mut list, "pop", &[integer(0)]), tainted());
        assert_eq!(collection_call(&mut list, "pop", &[]), parameter(1));
        assert_eq!(collection_call(&mut list, "clear", &[]), Value::clean());
        assert_eq!(list, Value::List(Vec::new()));
    }

    #[test]
    fn a_list_call_it_cannot_follow_merges_everything() {
        let mut list = Value::List(vec![tainted()]);
        let popped = collection_call(&mut list, "pop", &[integer(5)]);
        assert_eq!(popped, tainted());
        assert_eq!(list, tainted());

        let mut other = Value::List(Vec::new());
        assert_eq!(
            collection_call(&mut other, "insert", &[parameter(0), tainted()]).flow(),
            Flow::of(Atom::Parameter(0)).union(&Flow::of(Atom::Source))
        );
    }

    #[test]
    fn a_map_follows_its_keys() {
        let mut map = Value::Map(vec![
            ("token".to_owned(), tainted()),
            ("1".to_owned(), parameter(2)),
        ]);
        assert_eq!(collection_call(&mut map, "get", &[text("token")]), tainted());
        assert_eq!(
            collection_call(&mut map, "get", &[text("missing")]),
            Value::clean()
        );
        assert_eq!(
            collection_call(&mut map, "get", &[text("missing"), parameter(3)]),
            parameter(3)
        );
        assert_eq!(
            collection_call(&mut map, "get", &[integer(1), Value::clean()]),
            parameter(2)
        );
        assert_eq!(collection_call(&mut map, "keys", &[]), Value::clean());
        assert_eq!(
            collection_call(&mut map, "__contains__", &[tainted()]),
            Value::clean()
        );
        assert_eq!(collection_call(&mut map, "pop", &[text("token")]), tainted());
        assert_eq!(collection_call(&mut map, "clear", &[]), Value::clean());
        assert_eq!(map, Value::Map(Vec::new()));
    }

    #[test]
    fn a_map_key_that_is_not_a_constant_merges_everything() {
        let mut map = Value::Map(vec![("token".to_owned(), tainted())]);
        let read = collection_call(&mut map, "get", &[Value::Constant(Literal::Boolean(true))]);
        assert_eq!(read, tainted());
        assert_eq!(map, tainted());

        let mut missing = Value::Map(Vec::new());
        assert_eq!(
            collection_call(&mut missing, "pop", &[text("nada")]),
            Value::clean()
        );
        assert_eq!(missing, Value::clean());
    }

    #[test]
    fn a_value_that_is_not_a_collection_takes_everything() {
        let mut constant = text("abc");
        assert_eq!(collection_call(&mut constant, "append", &[tainted()]), tainted());
        assert_eq!(constant, tainted());
    }

    #[test]
    fn a_config_parser_is_a_map_by_section_and_option() {
        let mut entries = Vec::new();
        let set = config_call(&mut entries, "set", &[text("db"), text("url"), tainted()]);
        assert_eq!(set, Value::clean());
        assert_eq!(
            config_call(&mut entries, "set", &[text("db"), text("url"), parameter(0)]),
            Value::clean()
        );
        assert_eq!(entries.len(), 1);
        assert_eq!(
            config_call(&mut entries, "get", &[text("db"), text("url")]),
            parameter(0)
        );
        assert_eq!(
            config_call(&mut entries, "get", &[text("db"), text("user")]),
            Value::clean()
        );
        assert_eq!(
            config_call(&mut entries, "get", &[text("db"), tainted()]),
            parameter(0)
        );
        assert_eq!(
            config_call(
                &mut entries,
                "get",
                &[Value::Constant(Literal::Character('d')), text("url")]
            ),
            parameter(0)
        );
    }

    #[test]
    fn a_subscript_reads_the_constant_position_or_key() {
        let list = Value::List(vec![Value::clean(), tainted()]);
        assert_eq!(subscript(&list, &integer(-1)), tainted());
        assert_eq!(subscript(&list, &integer(-5)), tainted());
        assert_eq!(subscript(&list, &parameter(0)), tainted());

        let map = Value::Map(vec![("a".to_owned(), parameter(1))]);
        assert_eq!(subscript(&map, &text("a")), parameter(1));
        assert_eq!(subscript(&map, &text("b")), parameter(1));

        assert_eq!(subscript(&text("ABC"), &integer(1)), text("B"));
        assert_eq!(subscript(&text("ABC"), &integer(9)), Value::clean());
        assert_eq!(subscript(&tainted(), &integer(0)), tainted());
    }

    #[test]
    fn assigning_by_subscript_replaces_or_merges() {
        let mut list = Value::List(vec![Value::clean(), Value::clean()]);
        assign_subscript(&mut list, &integer(1), tainted());
        assert_eq!(list, Value::List(vec![Value::clean(), tainted()]));
        assign_subscript(&mut list, &integer(7), parameter(0));
        assert_eq!(
            list.flow(),
            Flow::of(Atom::Source).union(&Flow::of(Atom::Parameter(0)))
        );

        let mut map = Value::Map(vec![("a".to_owned(), Value::clean())]);
        assign_subscript(&mut map, &text("a"), tainted());
        assign_subscript(&mut map, &integer(2), parameter(1));
        assert_eq!(
            map,
            Value::Map(vec![("a".to_owned(), tainted()), ("2".to_owned(), parameter(1))])
        );
        assign_subscript(&mut map, &parameter(2), Value::clean());
        assert!(matches!(map, Value::Data(_)));

        let mut constant = text("x");
        assign_subscript(&mut constant, &integer(0), tainted());
        assert_eq!(constant, tainted());
    }
}
