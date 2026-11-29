use super::values::Literal;

pub fn as_number(literal: &Literal) -> Option<i64> {
    match literal {
        Literal::Integer(number) => Some(*number),
        Literal::Character(character) => Some(i64::from(u32::from(*character))),
        Literal::Text(_) | Literal::Boolean(_) => None,
    }
}

pub fn as_text(literal: &Literal) -> String {
    match literal {
        Literal::Text(written) => written.clone(),
        Literal::Integer(number) => number.to_string(),
        Literal::Character(character) => character.to_string(),
        Literal::Boolean(flag) => flag.to_string(),
    }
}

pub fn fold_binary(operator: &str, left: &Literal, right: &Literal) -> Option<Literal> {
    if operator == "+" && (matches!(left, Literal::Text(_)) || matches!(right, Literal::Text(_))) {
        return Some(Literal::Text(as_text(left) + &as_text(right)));
    }
    if let (Literal::Boolean(one), Literal::Boolean(two)) = (left, right) {
        return match operator {
            "&&" => Some(Literal::Boolean(*one && *two)),
            "||" => Some(Literal::Boolean(*one || *two)),
            "==" => Some(Literal::Boolean(one == two)),
            "!=" => Some(Literal::Boolean(one != two)),
            _ => None,
        };
    }
    let (one, two) = (as_number(left)?, as_number(right)?);
    let number = match operator {
        "+" => one.checked_add(two)?,
        "-" => one.checked_sub(two)?,
        "*" => one.checked_mul(two)?,
        "/" => one.checked_div(two)?,
        "%" => one.checked_rem(two)?,
        "<" => return Some(Literal::Boolean(one < two)),
        ">" => return Some(Literal::Boolean(one > two)),
        "<=" => return Some(Literal::Boolean(one <= two)),
        ">=" => return Some(Literal::Boolean(one >= two)),
        "==" => return Some(Literal::Boolean(one == two)),
        "!=" => return Some(Literal::Boolean(one != two)),
        _ => return None,
    };
    Some(Literal::Integer(number))
}

pub fn fold_unary(operator: &str, operand: &Literal) -> Option<Literal> {
    match (operator, operand) {
        ("!", Literal::Boolean(flag)) => Some(Literal::Boolean(!flag)),
        ("-", Literal::Integer(number)) => number.checked_neg().map(Literal::Integer),
        _ => None,
    }
}

fn index_of(arguments: &[Literal], position: usize) -> Option<usize> {
    as_number(arguments.get(position)?).and_then(|number| usize::try_from(number).ok())
}

// Lo que devuelve un método de `String` sobre un texto constante con argumentos constantes.
pub fn fold_text_method(receiver: &str, method: &str, arguments: &[Literal]) -> Option<Literal> {
    let characters: Vec<char> = receiver.chars().collect();
    let first_text = || match arguments.first() {
        Some(Literal::Text(written)) => Some(written.as_str()),
        _ => None,
    };
    match method {
        "charAt" => characters
            .get(index_of(arguments, 0)?)
            .copied()
            .map(Literal::Character),
        "length" => i64::try_from(characters.len()).ok().map(Literal::Integer),
        "substring" => {
            let start = index_of(arguments, 0)?;
            let end = if arguments.len() > 1 {
                index_of(arguments, 1)?
            } else {
                characters.len()
            };
            characters
                .get(start..end)
                .map(|slice| Literal::Text(slice.iter().collect()))
        }
        "toUpperCase" => Some(Literal::Text(receiver.to_uppercase())),
        "toLowerCase" => Some(Literal::Text(receiver.to_lowercase())),
        "trim" => Some(Literal::Text(receiver.trim().to_owned())),
        "isEmpty" => Some(Literal::Boolean(receiver.is_empty())),
        "equals" => Some(Literal::Boolean(first_text()? == receiver)),
        "contains" => Some(Literal::Boolean(receiver.contains(first_text()?))),
        "startsWith" => Some(Literal::Boolean(receiver.starts_with(first_text()?))),
        "endsWith" => Some(Literal::Boolean(receiver.ends_with(first_text()?))),
        "concat" => Some(Literal::Text(format!("{receiver}{}", first_text()?))),
        _ => None,
    }
}

pub const fn truth(literal: Option<&Literal>) -> Option<bool> {
    match literal {
        Some(Literal::Boolean(flag)) => Some(*flag),
        _ => None,
    }
}

pub fn same_label(subject: &Literal, label: &Literal) -> bool {
    match (subject, label) {
        (Literal::Text(one), Literal::Text(two)) => one == two,
        _ => as_number(subject).is_some_and(|one| as_number(label) == Some(one)),
    }
}

#[cfg(test)]
mod tests {
    use super::{as_text, fold_binary, fold_text_method, fold_unary, same_label};
    use crate::lint::taint::Literal;

    fn text(written: &str) -> Literal {
        Literal::Text(written.to_owned())
    }

    #[test]
    fn concatenation_turns_anything_next_to_a_text_into_text() {
        assert_eq!(
            fold_binary("+", &text("id="), &Literal::Integer(3)),
            Some(text("id=3"))
        );
        assert_eq!(
            fold_binary("+", &Literal::Character('c'), &text("!")),
            Some(text("c!"))
        );
        assert_eq!(
            fold_binary("+", &Literal::Boolean(true), &text("")),
            Some(text("true"))
        );
        assert_eq!(as_text(&Literal::Boolean(false)), "false");
    }

    #[test]
    fn booleans_fold_with_the_logical_and_equality_operators() {
        let (yes, no) = (Literal::Boolean(true), Literal::Boolean(false));
        assert_eq!(fold_binary("&&", &yes, &no), Some(no.clone()));
        assert_eq!(fold_binary("||", &yes, &no), Some(yes.clone()));
        assert_eq!(fold_binary("==", &yes, &yes), Some(yes.clone()));
        assert_eq!(fold_binary("!=", &yes, &yes), Some(no.clone()));
        assert_eq!(fold_binary("+", &yes, &no), None);
    }

    #[test]
    fn numbers_and_characters_fold_without_overflowing() {
        let (seven, two) = (Literal::Integer(7), Literal::Integer(2));
        assert_eq!(fold_binary("-", &seven, &two), Some(Literal::Integer(5)));
        assert_eq!(fold_binary("*", &seven, &two), Some(Literal::Integer(14)));
        assert_eq!(fold_binary("/", &seven, &two), Some(Literal::Integer(3)));
        assert_eq!(fold_binary("%", &seven, &two), Some(Literal::Integer(1)));
        assert_eq!(fold_binary("/", &seven, &Literal::Integer(0)), None);
        assert_eq!(
            fold_binary("+", &Literal::Integer(i64::MAX), &Literal::Integer(1)),
            None
        );
        assert_eq!(fold_binary(">", &seven, &two), Some(Literal::Boolean(true)));
        assert_eq!(fold_binary("<=", &seven, &two), Some(Literal::Boolean(false)));
        assert_eq!(fold_binary(">=", &seven, &seven), Some(Literal::Boolean(true)));
        assert_eq!(
            fold_binary("==", &Literal::Character('A'), &Literal::Integer(65)),
            Some(Literal::Boolean(true))
        );
        assert_eq!(fold_binary("!=", &seven, &two), Some(Literal::Boolean(true)));
        assert_eq!(fold_binary("<<", &seven, &two), None);
        assert_eq!(fold_binary("-", &text("a"), &two), None);
    }

    #[test]
    fn unary_operators_fold_negation_and_logical_not() {
        assert_eq!(
            fold_unary("!", &Literal::Boolean(true)),
            Some(Literal::Boolean(false))
        );
        assert_eq!(fold_unary("-", &Literal::Integer(4)), Some(Literal::Integer(-4)));
        assert_eq!(fold_unary("-", &Literal::Integer(i64::MIN)), None);
        assert_eq!(fold_unary("~", &Literal::Integer(4)), None);
    }

    #[test]
    fn string_methods_fold_on_constant_text() {
        let fold = |method: &str, arguments: &[Literal]| fold_text_method(" Ab ", method, arguments);
        assert_eq!(
            fold("charAt", &[Literal::Integer(1)]),
            Some(Literal::Character('A'))
        );
        assert_eq!(fold("charAt", &[Literal::Integer(-1)]), None);
        assert_eq!(fold("length", &[]), Some(Literal::Integer(4)));
        assert_eq!(fold("substring", &[Literal::Integer(1)]), Some(text("Ab ")));
        assert_eq!(
            fold("substring", &[Literal::Integer(1), Literal::Integer(3)]),
            Some(text("Ab"))
        );
        assert_eq!(
            fold("substring", &[Literal::Integer(3), Literal::Integer(1)]),
            None
        );
        assert_eq!(fold("substring", &[Literal::Integer(1), text("x")]), None);
        assert_eq!(fold("toUpperCase", &[]), Some(text(" AB ")));
        assert_eq!(fold("toLowerCase", &[]), Some(text(" ab ")));
        assert_eq!(fold("trim", &[]), Some(text("Ab")));
        assert_eq!(fold("isEmpty", &[]), Some(Literal::Boolean(false)));
        assert_eq!(fold("equals", &[text(" Ab ")]), Some(Literal::Boolean(true)));
        assert_eq!(fold("equals", &[Literal::Integer(1)]), None);
        assert_eq!(fold("contains", &[text("b")]), Some(Literal::Boolean(true)));
        assert_eq!(fold("startsWith", &[text("A")]), Some(Literal::Boolean(false)));
        assert_eq!(fold("endsWith", &[text(" ")]), Some(Literal::Boolean(true)));
        assert_eq!(fold("concat", &[text("!")]), Some(text(" Ab !")));
        assert_eq!(fold("repeat", &[Literal::Integer(2)]), None);
    }

    #[test]
    fn labels_match_by_text_or_by_number() {
        assert!(same_label(&text("a"), &text("a")));
        assert!(!same_label(&text("a"), &Literal::Integer(97)));
        assert!(same_label(&Literal::Character('a'), &Literal::Integer(97)));
        assert!(!same_label(&Literal::Boolean(true), &Literal::Integer(1)));
    }
}
