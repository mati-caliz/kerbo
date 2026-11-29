use std::path::Path;

use tree_sitter::{Node, Point};

use super::Report;
use super::ast::{COMMENT, text};
use crate::rules::PythonRule;

const SHEBANG: &str = "#!";

// EXE001 (shebang en un archivo sin permiso de ejecución) y EXE002 (archivo ejecutable sin shebang,
// que avisa al principio). Como ruff, sólo en Unix y fuera de WSL, donde todo archivo de Windows
// parece ejecutable.
pub fn reports(nodes: &[Node<'_>], source: &[u8], path: Option<&Path>) -> Vec<Report> {
    let Some(executable) = path.and_then(is_executable) else {
        return Vec::new();
    };
    let shebangs: Vec<Node<'_>> = nodes
        .iter()
        .copied()
        .filter(|node| node.kind() == COMMENT && text(*node, source).starts_with(SHEBANG))
        .collect();
    match (shebangs.is_empty(), executable) {
        (true, true) => vec![Report::at_point(PythonRule::EXE002, Point::default(), "")],
        (false, false) => shebangs
            .into_iter()
            .map(|shebang| Report::at(PythonRule::EXE001, shebang, ""))
            .collect(),
        _ => Vec::new(),
    }
}

pub fn is_executable(path: &Path) -> Option<bool> {
    permissions::is_executable(path)
}

#[cfg(unix)]
mod permissions {
    use std::os::unix::fs::PermissionsExt;
    use std::path::Path;
    use std::sync::OnceLock;

    const EXECUTABLE_BITS: u32 = 0o111;
    const LINUX: &str = "linux";
    const KERNEL_RELEASE: &str = "proc/sys/kernel/osrelease";
    const KERNEL_VERSION: &str = "proc/version";
    const MICROSOFT_KERNEL: &str = "microsoft";
    const CONTAINER_MARKERS: [&str; 2] = [".dockerenv", "run/.containerenv"];
    const CGROUPS: &str = "proc/self/cgroup";
    const CONTAINER_CGROUPS: [&str; 4] = ["docker", "/container", "/lxc", "kubepods"];
    const FILESYSTEM_ROOT: &str = "/";

    pub fn is_executable(path: &Path) -> Option<bool> {
        if is_wsl() {
            return None;
        }
        let metadata = path.metadata().ok()?;
        Some(metadata.permissions().mode() & EXECUTABLE_BITS != 0)
    }

    fn is_wsl() -> bool {
        static CACHED: OnceLock<bool> = OnceLock::new();
        *CACHED.get_or_init(|| std::env::consts::OS == LINUX && is_wsl_under(Path::new(FILESYSTEM_ROOT)))
    }

    // El `is_wsl` de ruff: un kernel de Microsoft que no es el de un contenedor sobre WSL2, porque ahí
    // el sistema de archivos sí tiene permisos de Unix.
    fn is_wsl_under(root: &Path) -> bool {
        let microsoft_kernel = std::fs::read_to_string(root.join(KERNEL_RELEASE))
            .or_else(|_| std::fs::read_to_string(root.join(KERNEL_VERSION)))
            .is_ok_and(|kernel| kernel.to_ascii_lowercase().contains(MICROSOFT_KERNEL));
        microsoft_kernel && !is_container_under(root)
    }

    fn is_container_under(root: &Path) -> bool {
        if CONTAINER_MARKERS
            .iter()
            .any(|marker| std::fs::metadata(root.join(marker)).is_ok())
        {
            return true;
        }
        std::fs::read_to_string(root.join(CGROUPS)).is_ok_and(|cgroups| {
            let cgroups = cgroups.to_ascii_lowercase();
            CONTAINER_CGROUPS.iter().any(|marker| cgroups.contains(marker))
        })
    }

    #[cfg(test)]
    mod tests {
        use super::is_wsl_under;
        use crate::test_support::TempTree;

        const WSL_KERNEL: &str = "5.15.167.4-microsoft-standard-WSL2";

        #[test]
        fn a_microsoft_kernel_outside_a_container_is_wsl() {
            let root = TempTree::new("wsl-kernel");
            root.write("proc/sys/kernel/osrelease", WSL_KERNEL);
            assert!(is_wsl_under(root.path()));
        }

        #[test]
        fn the_kernel_version_is_read_when_there_is_no_release() {
            let root = TempTree::new("wsl-version");
            root.write("proc/version", "Linux version 5.15 (Microsoft@Microsoft.com)");
            assert!(is_wsl_under(root.path()));
        }

        #[test]
        fn another_kernel_is_not_wsl() {
            let root = TempTree::new("linux-kernel");
            root.write("proc/sys/kernel/osrelease", "7.0.0-44-generic");
            assert!(!is_wsl_under(root.path()));
            assert!(!is_wsl_under(TempTree::new("no-kernel").path()));
        }

        #[test]
        fn a_container_over_wsl_keeps_the_unix_permissions() {
            for marker in [".dockerenv", "run/.containerenv"] {
                let root = TempTree::new("wsl-marker");
                root.write("proc/sys/kernel/osrelease", WSL_KERNEL);
                root.write(marker, "");
                assert!(!is_wsl_under(root.path()), "{marker}");
            }
            let root = TempTree::new("wsl-cgroup");
            root.write("proc/sys/kernel/osrelease", WSL_KERNEL);
            root.write("proc/self/cgroup", "0::/Kubepods/burstable/pod1");
            assert!(!is_wsl_under(root.path()));
            root.write("proc/self/cgroup", "0::/user.slice");
            assert!(is_wsl_under(root.path()));
        }
    }
}

#[cfg(not(unix))]
mod permissions {
    use std::path::Path;

    pub const fn is_executable(_path: &Path) -> Option<bool> {
        None
    }
}
