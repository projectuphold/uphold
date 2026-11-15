use std::path::PathBuf;
use std::process::Command;

fn main() {
    let target_os = std::env::var("CARGO_CFG_TARGET_OS").unwrap_or_default();
    if target_os == "android" {
        println!("cargo:rustc-link-lib=c++_static");
        println!("cargo:rustc-link-lib=c++abi");
    } else if target_os == "windows" {
        let manifest_dir = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap());
        let ico_path = manifest_dir.join("..").join("assets").join("brand").join("uphold.ico");
        println!("cargo:rerun-if-changed={}", ico_path.display());
        if ico_path.exists() {
            let out_dir = PathBuf::from(std::env::var("OUT_DIR").unwrap());
            let rc_path = out_dir.join("uphold_icon.rc");
            let res_obj = out_dir.join("uphold_icon.o");
            let escaped_ico = ico_path.to_string_lossy().replace('\\', "/");
            let rc_content = format!("1 ICON \"{}\"\n", escaped_ico);
            if std::fs::write(&rc_path, rc_content).is_ok() {
                let windres = if Command::new("llvm-windres").arg("--version").output().is_ok() {
                    "llvm-windres"
                } else {
                    "windres"
                };
                if let Ok(status) = Command::new(windres)
                    .args(["-i", &rc_path.to_string_lossy(), "-o", &res_obj.to_string_lossy(), "-O", "coff"])
                    .status()
                {
                    if status.success() && res_obj.exists() {
                        println!("cargo:rustc-link-arg-bins={}", res_obj.display());
                    }
                }
            }
        }
    }
}
