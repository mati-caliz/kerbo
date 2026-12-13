use crate::formatter::java::newlines::utf16_len;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum CaseFormat {
    Uppercase,
    Lowercase,
    UpperCamel,
    LowerCamel,
}

fn case_format(name: &str) -> CaseFormat {
    let mut first_uppercase = None;
    let mut has_uppercase = false;
    let mut has_lowercase = false;
    for character in name.chars().filter(|character| character.is_alphabetic()) {
        first_uppercase.get_or_insert_with(|| character.is_uppercase());
        has_uppercase |= character.is_uppercase();
        has_lowercase |= character.is_lowercase();
    }
    if first_uppercase == Some(true) {
        if has_lowercase || utf16_len(name) == 1 {
            CaseFormat::UpperCamel
        } else {
            CaseFormat::Uppercase
        }
    } else if has_uppercase {
        CaseFormat::LowerCamel
    } else {
        CaseFormat::Lowercase
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum TypeParseState {
    Start,
    Type,
    FirstStaticMember,
    Reject,
    Ambiguous,
}

impl TypeParseState {
    const fn next(self, format: CaseFormat) -> Self {
        match (self, format) {
            (Self::Start | Self::Ambiguous, CaseFormat::Uppercase) => Self::Ambiguous,
            (Self::Start, CaseFormat::Lowercase) => Self::Start,
            (Self::Start | Self::Type | Self::Ambiguous, CaseFormat::UpperCamel) => Self::Type,
            (Self::Type, CaseFormat::Uppercase | CaseFormat::LowerCamel | CaseFormat::Lowercase) => {
                Self::FirstStaticMember
            }
            (Self::Start | Self::Ambiguous, CaseFormat::LowerCamel)
            | (Self::Ambiguous, CaseFormat::Lowercase)
            | (Self::FirstStaticMember | Self::Reject, _) => Self::Reject,
        }
    }

    const fn is_single_unit(self) -> bool {
        matches!(self, Self::Type | Self::FirstStaticMember)
    }
}

// `TypeNameClassifier.typePrefixLength`: cuántos nombres del principio forman un tipo
// (`com.foo.Bar` en `com.foo.Bar.baz()`), según mayúsculas y minúsculas.
pub fn type_prefix_length(names: &[&str]) -> Option<usize> {
    let mut state = TypeParseState::Start;
    let mut type_length = None;
    for (position, name) in names.iter().enumerate() {
        state = state.next(case_format(name));
        if state == TypeParseState::Reject {
            break;
        }
        if state.is_single_unit() {
            type_length = Some(position);
        }
    }
    type_length
}
