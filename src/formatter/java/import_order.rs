use std::cmp::Ordering;

use super::input::{JavaInput, Tok};
use super::newlines::{guess_line_separator, is_guava_whitespace};

const IMPORT: &str = "import";
const IMPORT_OR_CLASS_START: [&str; 4] = [IMPORT, "class", "interface", "enum"];
const SEMICOLON: &str = ";";

// Por qué gjf no puede ordenar los imports: el archivo queda como está.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ImportsError {
    pub position: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum ImportType {
    Static,
    Module,
    Normal,
}

impl ImportType {
    const fn keyword(self) -> &'static str {
        match self {
            Self::Static => "static ",
            Self::Module => "module ",
            Self::Normal => "",
        }
    }
}

#[derive(Debug, Clone)]
struct Import {
    imported: String,
    trailing: String,
    kind: ImportType,
}

impl Import {
    // Orden de Google: primero los `static`, después por nombre (como `String.compareTo`).
    fn compare(&self, other: &Self) -> Ordering {
        self.kind
            .cmp(&other.kind)
            .then_with(|| self.imported.encode_utf16().cmp(other.imported.encode_utf16()))
    }

    fn write(&self, line_separator: &str, text: &mut String) {
        text.push_str("import ");
        text.push_str(self.kind.keyword());
        text.push_str(&self.imported);
        text.push(';');
        if self.trailing.trim().is_empty() {
            text.push_str(line_separator);
        } else {
            text.push_str(&self.trailing);
        }
    }
}

struct Scanner<'input> {
    toks: &'input [Tok],
}

impl Scanner<'_> {
    fn text(&self, index: usize) -> &str {
        self.toks.get(index).map_or("", |tok| tok.text.as_str())
    }

    fn is_identifier(&self, index: usize) -> bool {
        self.text(index)
            .chars()
            .next()
            .is_some_and(|first| first.is_alphabetic() || first == '_' || first == '$')
    }

    fn is_space(&self, index: usize) -> bool {
        self.text(index).starts_with([' ', '\t', '\u{000C}'])
    }

    fn is_newline(&self, index: usize) -> bool {
        self.toks.get(index).is_some_and(Tok::is_newline)
    }

    fn is_slash_slash_comment(&self, index: usize) -> bool {
        self.toks.get(index).is_some_and(Tok::is_slash_slash_comment)
    }

    fn error(&self, index: usize) -> ImportsError {
        ImportsError {
            position: self.toks.get(index).map_or(0, |tok| tok.position),
        }
    }

    fn find_import_or_class(&self, start: usize) -> Option<usize> {
        (start..self.toks.len())
            .find(|index| self.is_identifier(*index) && IMPORT_OR_CLASS_START.contains(&self.text(*index)))
    }

    fn joined(&self, start: usize, end: usize) -> String {
        (start..end).map(|index| self.text(index)).collect()
    }

    fn skip_space(&self, index: usize) -> usize {
        if self.is_space(index) {
            index.saturating_add(1)
        } else {
            index
        }
    }

    fn skip_semicolons(&self, index: usize) -> usize {
        let mut index = index;
        while self.text(index) == SEMICOLON {
            index = index.saturating_add(1);
        }
        index
    }

    // `scanImported`: `a.b.C` o `a.b.*`, sin espacios adentro.
    fn imported(&self, start: usize) -> Result<(String, usize), ImportsError> {
        let mut index = start;
        let mut imported = String::new();
        loop {
            imported.push_str(self.text(index));
            index = index.saturating_add(1);
            if self.text(index) != "." {
                return Ok((imported, index));
            }
            imported.push('.');
            index = index.saturating_add(1);
            if self.text(index) == "*" {
                imported.push('*');
                return Ok((imported, index.saturating_add(1)));
            }
            if !self.is_identifier(index) {
                return Err(self.error(index));
            }
        }
    }

    // Los `//` y saltos de línea que siguen al `;` van con el import.
    fn trailing(&self, start: usize) -> (String, usize) {
        let mut index = start;
        let mut trailing = String::new();
        if self.is_space(index) {
            trailing.push_str(self.text(index));
            index = index.saturating_add(1);
        }
        if self.is_newline(index) {
            trailing.push_str(self.text(index));
            index = index.saturating_add(1);
        }
        while self.is_slash_slash_comment(index) {
            trailing.push_str(self.text(index));
            index = index.saturating_add(1);
            if self.is_newline(index) {
                trailing.push_str(self.text(index));
                index = index.saturating_add(1);
            }
        }
        (trailing, index)
    }

    fn import(&self, start: usize) -> Result<(Import, usize), ImportsError> {
        let mut index = self.skip_space(start.saturating_add(1));
        let kind = match self.text(index) {
            "static" => ImportType::Static,
            "module" => ImportType::Module,
            _ => ImportType::Normal,
        };
        if kind != ImportType::Normal {
            index = self.skip_space(index.saturating_add(1));
        }
        if !self.is_identifier(index) {
            return Err(self.error(index));
        }
        let (imported, after) = self.imported(index)?;
        index = self.skip_space(after);
        if self.text(index) != SEMICOLON {
            return Err(self.error(index));
        }
        let (trailing, after_trailing) = self.trailing(self.skip_semicolons(index));
        let import = Import {
            imported,
            trailing,
            kind,
        };
        Ok((import, self.skip_semicolons(after_trailing)))
    }

    // `scanImports`: los imports seguidos, con líneas en blanco entre medio.
    fn imports(&self, start: usize) -> Result<(Vec<Import>, usize), ImportsError> {
        let mut imports: Vec<Import> = Vec::new();
        let mut index = start;
        let mut after_last_import = start;
        while index < self.toks.len() && self.text(index) == IMPORT {
            let (import, after) = self.import(index)?;
            if !imports.iter().any(|seen| seen.compare(&import).is_eq()) {
                imports.push(import);
            }
            after_last_import = after;
            index = after;
            while self.is_newline(index) || self.is_space(index) {
                index = index.saturating_add(1);
            }
        }
        imports.sort_by(Import::compare);
        Ok((imports, after_last_import))
    }
}

fn sorted_imports(imports: &[Import], line_separator: &str) -> String {
    let mut text = String::new();
    let mut previous = imports.first().map(|import| import.kind);
    for import in imports {
        if previous != Some(import.kind) {
            text.push_str(line_separator);
        }
        import.write(line_separator, &mut text);
        previous = Some(import.kind);
    }
    text
}

// `ImportOrderer.reorderImports`: los imports ordenados, los `static` primero y separados por una
// línea en blanco, y una línea en blanco antes de lo que sigue.
pub fn reorder_imports(source: &str) -> Result<String, ImportsError> {
    let Ok(input) = JavaInput::new(source) else {
        return Ok(source.to_owned());
    };
    let scanner = Scanner { toks: &input.toks };
    let Some(first_import) = scanner
        .find_import_or_class(0)
        .filter(|index| scanner.text(*index) == IMPORT)
    else {
        return Ok(source.to_owned());
    };
    let unindented = if first_import > 0 && scanner.is_space(first_import.saturating_sub(1)) {
        first_import.saturating_sub(1)
    } else {
        first_import
    };
    let (imports, after_last_import) = scanner.imports(first_import)?;
    if let Some(later) = scanner
        .find_import_or_class(after_last_import)
        .filter(|index| scanner.text(*index) == IMPORT)
    {
        return Err(scanner.error(later));
    }
    let line_separator = guess_line_separator(source);
    let prefix = scanner.joined(0, unindented);
    let mut result = prefix.clone();
    if !prefix.is_empty() && !prefix.ends_with(['\n', '\r']) {
        result.push_str(line_separator);
        result.push_str(line_separator);
    }
    result.push_str(&sorted_imports(&imports, line_separator));
    let tail = scanner.joined(after_last_import, input.toks.len());
    let tail = tail.trim_start_matches(is_guava_whitespace);
    if !tail.is_empty() {
        result.push_str(line_separator);
        result.push_str(tail);
    }
    Ok(result)
}
