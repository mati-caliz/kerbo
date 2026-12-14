use unicode_width::UnicodeWidthChar;

const FIRST_PRINTABLE_ASCII: char = ' ';
const LAST_ASCII: char = '\u{7F}';

const fn is_control(character: char) -> bool {
    matches!(character, '\u{0}'..='\u{1F}' | '\u{7F}'..='\u{9F}')
}

// `getStringWidth` de Prettier: en ASCII imprimible, un carácter por columna; fuera de ASCII, sin
// los de control ni las marcas que no ocupan lugar, y los anchos de Asia oriental en dos columnas.
pub fn string_width(text: &str) -> usize {
    if text
        .chars()
        .all(|character| (FIRST_PRINTABLE_ASCII..=LAST_ASCII).contains(&character))
    {
        return text.len();
    }
    text.chars()
        .filter(|character| !is_control(*character))
        .map(|character| character.width().unwrap_or_default())
        .sum()
}
