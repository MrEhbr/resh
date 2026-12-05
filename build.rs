//! Sets `cfg(rex_on_path)` when an executable `rex` is on `PATH`, for the tests that run a Rex
//! server.

use std::{env, os::unix::fs::PermissionsExt, path::Path};

fn main() {
    println!("cargo::rustc-check-cfg=cfg(rex_on_path)");
    println!("cargo::rerun-if-env-changed=PATH");
    let rex =
        env::var_os("PATH").iter().flat_map(env::split_paths).map(|dir| dir.join("rex")).find(|rex| is_executable(rex));
    if let Some(rex) = rex {
        println!("cargo::rerun-if-changed={}", rex.display());
        println!("cargo::rustc-cfg=rex_on_path");
    }
}

fn is_executable(path: &Path) -> bool {
    path.metadata().is_ok_and(|meta| meta.is_file() && meta.permissions().mode() & 0o111 != 0)
}
