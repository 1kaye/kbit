use std::process::Command;

fn main() {
    println!("cargo:rerun-if-changed=build.rs");

    if let Ok(out) = Command::new("pkg-config")
        .args(["--libs", "wayland-client", "wayland-cursor", "xkbcommon"])
        .output()
        && out.status.success()
    {
        let stdout = String::from_utf8_lossy(&out.stdout);
        for tok in stdout.split_whitespace() {
            if let Some(lib) = tok.strip_prefix("-l") {
                println!("cargo:rustc-link-lib={lib}");
            } else if let Some(dir) = tok.strip_prefix("-L") {
                println!("cargo:rustc-link-search=native={dir}");
            }
        }
        return;
    }

    println!("cargo:rustc-link-lib=wayland-client");
    println!("cargo:rustc-link-lib=wayland-cursor");
    println!("cargo:rustc-link-lib=xkbcommon");
    println!("cargo:rustc-link-lib=m");
}
