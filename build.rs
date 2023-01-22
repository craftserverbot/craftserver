use cargo_lock::Lockfile;
use std::{env, path::Path, process::Command};

fn main() {
    // trigger recompilation when a new migration is added
    println!("cargo:rerun-if-changed=migrations");

    let manifest_dir = env::var_os("CARGO_MANIFEST_DIR").unwrap();
    let manifest_dir = Path::new(&manifest_dir);
    let lockfile = Lockfile::load(manifest_dir.join("Cargo.lock")).unwrap();

    let package_git_ref = Command::new("git")
        .args(["rev-parse", "--short", "HEAD"])
        .current_dir(manifest_dir)
        .output()
        .unwrap()
        .stdout;
    let package_git_ref = String::from_utf8(package_git_ref).unwrap();

    println!("cargo:rustc-env=GIT_REF={}", package_git_ref);

    for package in lockfile.packages {
        let version = package.version.to_string();
        println!(
            "cargo:rustc-env={}_VERSION={}",
            package.name.as_str(),
            version
        );

        if let Some(source) = package.source {
            if let Some(git_ref) = source.precise() {
                let mut git_ref = git_ref.to_string();
                git_ref.truncate(package_git_ref.len());

                eprintln!("{:?}", source);
                println!(
                    "cargo:rustc-env={}_GIT_REF={}",
                    package.name.as_str().replace('-', "_"),
                    git_ref
                );
            }
        }
    }

    println!("cargo:rerun-if-changed=build.env");
    let build_env_path = manifest_dir.join("build.env");
    let env_vars = dotenvy::from_path_iter(build_env_path).unwrap();

    for var in env_vars {
        let (key, value) = var.unwrap();
        println!("cargo:rustc-env={}={}", key, value);
    }
}
