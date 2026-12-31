//! Compiles the shaders, so that the app starts at once. Without Apple's shader compiler the app
//! compiles them itself when it starts.

use std::{env, fs, path::Path, process::Command};

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=src/scene.metal");
    let out = Path::new(&env::var("OUT_DIR").unwrap()).join("scene.metallib");
    let there = Command::new("xcrun").args(["-sdk", "macosx", "--find", "metal"]).output().is_ok_and(|o| o.status.success());
    if there {
        let made = Command::new("xcrun")
            .args(["-sdk", "macosx", "metal", "-O2", "-std=metal3.1", "-mmacosx-version-min=14.0", "src/scene.metal", "-o"])
            .arg(&out)
            .output();
        match made {
            Ok(o) if o.status.success() => return,
            Ok(o) => {
                let why = String::from_utf8_lossy(&o.stderr).into_owned();
                // A shader with a fault must stop the build. A compiler that is not installed must not.
                assert!(!why.contains("error:") || why.contains("missing Metal Toolchain"), "scene.metal: {why}");
            }
            Err(_) => {}
        }
    }
    fs::write(&out, b"").unwrap();
}
