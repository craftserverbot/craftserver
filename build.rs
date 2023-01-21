use cargo_lock::Lockfile;
use std::{env, path::Path};

fn main() {
    // trigger recompilation when a new migration is added
    println!("cargo:rerun-if-changed=migrations");

    let manifest_dir = env::var_os("CARGO_MANIFEST_DIR").unwrap();
    let manifest_dir = Path::new(&manifest_dir);
    let lockfile = Lockfile::load(manifest_dir.join("Cargo.lock")).unwrap();

    for package in lockfile.packages {
        if package.name.as_str() == "elytra-ping" {
            let version = package.version.to_string();
            println!("cargo:rustc-env=ELYTRA_PING_VERSION={}", version);
            break;
        }
    }
}
