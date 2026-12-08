const LINE_FEED: u8 = b'\n';
const INDENTATION: [u8; 2] = *b" \t";

// El principio de la línea donde está el byte: justo después del salto anterior.
pub fn line_start(source: &[u8], offset: usize) -> usize {
    source
        .get(..offset)
        .and_then(|before| before.iter().rposition(|byte| *byte == LINE_FEED))
        .map_or(0, |newline| newline.saturating_add(1))
}

// El final de la línea donde está el byte, antes del salto (o el final del texto).
pub fn line_end(source: &[u8], offset: usize) -> usize {
    source
        .get(offset..)
        .and_then(|after| after.iter().position(|byte| *byte == LINE_FEED))
        .map_or(source.len(), |distance| offset.saturating_add(distance))
}

// El final de la línea con su salto: donde empieza la siguiente.
pub fn full_line_end(source: &[u8], offset: usize) -> usize {
    let end = line_end(source, offset);
    if end < source.len() {
        end.saturating_add(1)
    } else {
        end
    }
}

// Lo que hay entre el principio de la línea y el byte, si son sólo espacios y tabs: la sangría de
// algo que empieza la línea.
pub fn leading_indentation(source: &[u8], offset: usize) -> Option<&[u8]> {
    let indentation = source.get(line_start(source, offset)..offset)?;
    indentation
        .iter()
        .all(|byte| INDENTATION.contains(byte))
        .then_some(indentation)
}
