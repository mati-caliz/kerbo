use std::fs;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use crate::lint::go::platform::GoPlatform;

pub const SOURCE: &str = include_str!("helper.go");
// Los demás archivos del paquete `main` del helper, con el nombre con que se escriben.
const OTHER_SOURCES: [(&str, &str); 14] = [
    ("deprecated.go", include_str!("deprecated.go")),
    ("errcheck_options.go", include_str!("errcheck_options.go")),
    ("de_morgan.go", include_str!("de_morgan.go")),
    ("stdmethods.go", include_str!("stdmethods.go")),
    ("staticcheck_tail.go", include_str!("staticcheck_tail.go")),
    ("staticcheck_patterns.go", include_str!("staticcheck_patterns.go")),
    ("staticcheck_simple.go", include_str!("staticcheck_simple.go")),
    ("staticcheck_checks.go", include_str!("staticcheck_checks.go")),
    ("staticcheck_shapes.go", include_str!("staticcheck_shapes.go")),
    ("unused.go", include_str!("unused.go")),
    ("unused_graph.go", include_str!("unused_graph.go")),
    ("unused_implements.go", include_str!("unused_implements.go")),
    ("unused_unify.go", include_str!("unused_unify.go")),
    ("stdlib_deprecations.go", include_str!("stdlib_deprecations.go")),
];
const MODULE: &str = "module kerbo-go-types\n\ngo 1.22\n";
const SOURCE_FILE: &str = "main.go";
const MODULE_FILE: &str = "go.mod";
const GO: &str = "go";
const BUILD: &str = "build";
const OUTPUT_FLAG: &str = "-o";
const TAGS_FLAG: &str = "-tags";
const TAG_SEPARATOR: &str = ",";
const PLATFORM_VARIABLES: &[&str] = &["GOOS", "GOARCH", "CGO_ENABLED", "GOFLAGS"];
const OS_VARIABLE: &str = "GOOS";
const ARCH_VARIABLE: &str = "GOARCH";
const CGO_VARIABLE: &str = "CGO_ENABLED";
const CGO_ON: &str = "1";
const CGO_OFF: &str = "0";
const INCOMPLETE_EXIT: i32 = 3;
#[cfg(windows)]
const BINARY: &str = "kerbo-go-types.exe";
#[cfg(not(windows))]
const BINARY: &str = "kerbo-go-types";
#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

// Lo que escribe el helper para el módulo, una línea JSON por archivo, y si se puede guardar: no
// si a algún paquete le faltó lo exportado de una dependencia.
#[derive(Debug)]
pub struct HelperOutput {
    pub lines: String,
    pub complete: bool,
}

pub fn facts(directory: &Path, module_root: &Path, platform: &GoPlatform) -> Result<HelperOutput, String> {
    let binary = built_helper(directory)?;
    let mut command = quiet(Command::new(&binary));
    if !platform.build_tags().is_empty() {
        command
            .arg(TAGS_FLAG)
            .arg(platform.build_tags().join(TAG_SEPARATOR));
    }
    command
        .arg(module_root)
        .current_dir(module_root)
        .env(OS_VARIABLE, platform.os())
        .env(ARCH_VARIABLE, platform.arch())
        .env(CGO_VARIABLE, if platform.cgo() { CGO_ON } else { CGO_OFF });
    let output = command.output().map_err(|error| error.to_string())?;
    let complete = output.status.success();
    if !complete && output.status.code() != Some(INCOMPLETE_EXIT) {
        return Err(String::from_utf8_lossy(&output.stderr).trim().to_owned());
    }
    let lines = String::from_utf8(output.stdout).map_err(|error| error.to_string())?;
    Ok(HelperOutput { lines, complete })
}

// Todos los archivos del helper: cambiar cualquiera cambia el binario y los hechos que da.
pub fn hash_sources(hasher: &mut DefaultHasher) {
    SOURCE.hash(hasher);
    OTHER_SOURCES.hash(hasher);
}

// El helper se compila una vez por versión de su fuente, para la máquina, con el `go` del sistema.
fn built_helper(directory: &Path) -> Result<PathBuf, String> {
    let mut hasher = DefaultHasher::new();
    hash_sources(&mut hasher);
    let home = directory.join(format!("{:016x}", hasher.finish()));
    let binary = home.join(BINARY);
    if binary.is_file() {
        return Ok(binary);
    }
    fs::create_dir_all(&home).map_err(|error| error.to_string())?;
    fs::write(home.join(SOURCE_FILE), SOURCE).map_err(|error| error.to_string())?;
    for (name, contents) in OTHER_SOURCES {
        fs::write(home.join(name), contents).map_err(|error| error.to_string())?;
    }
    fs::write(home.join(MODULE_FILE), MODULE).map_err(|error| error.to_string())?;
    let mut command = quiet(Command::new(GO));
    for variable in PLATFORM_VARIABLES {
        command.env_remove(variable);
    }
    let output = command
        .args([BUILD, OUTPUT_FLAG])
        .arg(&binary)
        .arg(".")
        .current_dir(&home)
        .env(CGO_VARIABLE, CGO_OFF)
        .output()
        .map_err(|error| format!("{GO}: {error}"))?;
    if output.status.success() {
        Ok(binary)
    } else {
        Err(String::from_utf8_lossy(&output.stderr).trim().to_owned())
    }
}

fn quiet(mut command: Command) -> Command {
    command.stdin(Stdio::null());
    hide_window(&mut command);
    command
}

#[cfg(windows)]
fn hide_window(command: &mut Command) {
    use std::os::windows::process::CommandExt;
    command.creation_flags(CREATE_NO_WINDOW);
}

#[cfg(not(windows))]
const fn hide_window(_command: &mut Command) {}

#[cfg(test)]
#[cfg(unix)]
mod tests {
    use std::fs;
    use std::hash::{DefaultHasher, Hasher};
    use std::os::unix::fs::PermissionsExt;
    use std::path::Path;

    use super::{BINARY, facts, hash_sources};
    use crate::config::GoTarget;
    use crate::lint::go::platform::GoPlatform;
    use crate::test_support::TempTree;

    const EXECUTABLE: u32 = 0o755;

    // Un helper ya compilado en la caché: imprime los argumentos y la plataforma, y sale con el código pedido.
    fn cached_helper(cache: &Path, body: &str) {
        let mut hasher = DefaultHasher::new();
        hash_sources(&mut hasher);
        let home = cache.join(format!("{:016x}", hasher.finish()));
        fs::create_dir_all(&home).expect("se crea la carpeta del helper");
        let binary = home.join(BINARY);
        fs::write(&binary, format!("#!/bin/sh\n{body}\n")).expect("se escribe el helper");
        fs::set_permissions(&binary, fs::Permissions::from_mode(EXECUTABLE))
            .expect("el helper es ejecutable");
    }

    fn platform(build_tags: &[&str]) -> GoPlatform {
        GoPlatform::of(&GoTarget {
            goos: Some("linux".to_owned()),
            goarch: Some("arm64".to_owned()),
            build_tags: build_tags.iter().map(|tag| (*tag).to_owned()).collect(),
            ..GoTarget::default()
        })
    }

    #[test]
    fn runs_the_cached_helper_with_the_platform_and_the_tags() {
        let cache = TempTree::new("go-helper-ok");
        let module = TempTree::new("go-helper-module");
        cached_helper(cache.path(), r#"echo "$1 $2 $GOOS $GOARCH $CGO_ENABLED""#);
        let output =
            facts(cache.path(), module.path(), &platform(&["integration", "e2e"])).expect("el helper corre");
        assert!(output.complete);
        assert_eq!(output.lines, "-tags integration,e2e linux arm64 0\n");
    }

    #[test]
    fn without_tags_it_only_passes_the_module() {
        let cache = TempTree::new("go-helper-plain");
        let module = TempTree::new("go-helper-plain-module");
        cached_helper(cache.path(), r#"echo "$#""#);
        let output = facts(cache.path(), module.path(), &platform(&[])).expect("el helper corre");
        assert_eq!(output.lines, "1\n");
    }

    #[test]
    fn a_package_without_its_dependencies_gives_incomplete_facts() {
        let cache = TempTree::new("go-helper-incomplete");
        let module = TempTree::new("go-helper-incomplete-module");
        cached_helper(cache.path(), "echo '{}'\nexit 3");
        let output = facts(cache.path(), module.path(), &platform(&[])).expect("el helper corre");
        assert!(!output.complete);
        assert_eq!(output.lines, "{}\n");
    }

    #[test]
    fn a_failing_helper_reports_its_error() {
        let cache = TempTree::new("go-helper-fails");
        let module = TempTree::new("go-helper-fails-module");
        cached_helper(cache.path(), "echo '  no compila  ' >&2\nexit 1");
        assert_eq!(
            facts(cache.path(), module.path(), &platform(&[])).expect_err("el helper falla"),
            "no compila"
        );
    }

    #[test]
    fn output_that_is_not_text_is_an_error() {
        let cache = TempTree::new("go-helper-binary");
        let module = TempTree::new("go-helper-binary-module");
        cached_helper(cache.path(), r"printf '\377'");
        assert!(facts(cache.path(), module.path(), &platform(&[])).is_err());
    }
}
