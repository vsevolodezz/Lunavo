use std::{env, fs, path::PathBuf, process::Command};
fn main() {
    if env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    println!("cargo:rerun-if-changed=../../assets/lunavo.ico");
    println!("cargo:rerun-if-changed=icon.rc");
    let msvc = env::var("CARGO_CFG_TARGET_ENV").unwrap() == "msvc";
    let out_dir = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    // Windows file properties must report the same Cargo version as Settings
    // and the update checker, rather than a separate hardcoded number.
    let version = env::var("CARGO_PKG_VERSION").expect("Cargo app version");
    let parts: Vec<u16> = version.split('.').map(|s| s.parse().expect("stable PE version")).collect();
    assert_eq!(parts.len(), 3, "stable PE version must be X.Y.Z");
    let numeric = format!("{},{},{},0", parts[0], parts[1], parts[2]);
    let icon = PathBuf::from(env::var_os("CARGO_MANIFEST_DIR").unwrap())
        .join("../../assets/lunavo.ico");
    let icon = icon.to_string_lossy().replace('\\', "\\\\");
    let resource = fs::read_to_string("icon.rc").expect("resource template")
        .replace("@ICON_PATH@", &icon)
        .replace("@VERSION_NUM@", &numeric)
        .replace("@FILE_VERSION@", &format!("{version}.0"))
        .replace("@PRODUCT_VERSION@", &version);
    let rc = out_dir.join("lunavo.rc");
    fs::write(&rc, resource).expect("write versioned resource");
    let out = out_dir.join(if msvc {
        "icon.res"
    } else {
        "icon.o"
    });
    let status = if msvc {
        Command::new("rc.exe")
            .args(["/nologo", "/fo"])
            .arg(&out)
            .arg(&rc)
            .status()
    } else {
        Command::new("windres")
            .arg("-i").arg(&rc)
            .args(["-O", "coff", "-o"])
            .arg(&out)
            .status()
    };
    assert!(status.expect("Windows resource compiler").success());
    println!("cargo:rustc-link-arg-bin=lunavo={}", out.display());
}
