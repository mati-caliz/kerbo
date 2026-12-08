use std::fs;
use std::path::{Path, PathBuf};
use std::process;

const TEMPORARY_EXTENSION: &str = "tmp";

// Al lado del archivo y con el número del proceso: dos procesos que escriben a la vez no se pisan
// el temporal, y el que renombra último gana entero.
pub fn temporary_path(path: &Path) -> PathBuf {
    path.with_extension(format!("{}.{TEMPORARY_EXTENSION}", process::id()))
}

// Escribe en un temporal y lo renombra: quien lee ve el archivo viejo o el nuevo, nunca uno a medias.
// Si falla, el archivo queda como estaba y el temporal se borra.
pub fn write_atomically(path: &Path, bytes: &[u8]) {
    let temporary = temporary_path(path);
    let written = fs::write(&temporary, bytes).and_then(|()| fs::rename(&temporary, path));
    if written.is_err() {
        let _removed = fs::remove_file(&temporary);
    }
}
