use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

const PROTOCOLS: &[(&str, &str)] = &[
    ("stable/xdg-shell/xdg-shell.xml", "xdg-shell"),
    (
        "unstable/xdg-decoration/xdg-decoration-unstable-v1.xml",
        "xdg-decoration-unstable-v1",
    ),
    ("stable/viewporter/viewporter.xml", "viewporter"),
    (
        "staging/fractional-scale/fractional-scale-v1.xml",
        "fractional-scale-v1",
    ),
    (
        "unstable/tablet/tablet-unstable-v2.xml",
        "tablet-unstable-v2",
    ),
    (
        "staging/cursor-shape/cursor-shape-v1.xml",
        "cursor-shape-v1",
    ),
    (
        "unstable/xdg-foreign/xdg-foreign-unstable-v2.xml",
        "xdg-foreign-unstable-v2",
    ),
    (
        "unstable/primary-selection/primary-selection-unstable-v1.xml",
        "primary-selection-unstable-v1",
    ),
    (
        "unstable/text-input/text-input-unstable-v3.xml",
        "text-input-unstable-v3",
    ),
];

fn pkg_config(args: &[&str]) -> Option<String> {
    let out = Command::new("pkg-config").args(args).output().ok()?;
    if !out.status.success() {
        return None;
    }
    Some(String::from_utf8_lossy(&out.stdout).trim().to_string())
}

fn generate_protocols(out_dir: &Path, proto_root: &Path) -> Vec<PathBuf> {
    let proto_out = out_dir.join("proto");
    fs::create_dir_all(&proto_out).expect("failed to create proto output dir");

    let mut c_files = Vec::with_capacity(PROTOCOLS.len());
    for &(rel_xml, stem) in PROTOCOLS {
        let xml_path = proto_root.join(rel_xml);
        let c_path = proto_out.join(format!("{stem}-client-protocol.c"));
        let h_path = proto_out.join(format!("{stem}-client-protocol.h"));

        let st_h = Command::new("wayland-scanner")
            .arg("client-header")
            .arg(&xml_path)
            .arg(&h_path)
            .status()
            .expect("failed to run wayland-scanner client-header");
        assert!(st_h.success(), "wayland-scanner client-header failed for {stem}");

        let st_c = Command::new("wayland-scanner")
            .arg("public-code")
            .arg(&xml_path)
            .arg(&c_path)
            .status()
            .expect("failed to run wayland-scanner public-code");
        assert!(st_c.success(), "wayland-scanner public-code failed for {stem}");

        c_files.push(c_path);
    }
    c_files
}

fn compile_static_lib(out_dir: &Path, c_files: &[PathBuf], cflags: &[String]) {
    let cc = env::var("CC").unwrap_or_else(|_| "cc".to_string());
    let ar = env::var("AR").unwrap_or_else(|_| "ar".to_string());
    let proto_dir = out_dir.join("proto");

    let mut objs = Vec::with_capacity(c_files.len());
    for c_path in c_files {
        let obj_path = c_path.with_extension("o");
        let mut cmd = Command::new(&cc);
        cmd.args([
            "-std=c11",
            "-O2",
            "-fPIC",
            "-ffunction-sections",
            "-fdata-sections",
            "-c",
        ]);
        cmd.arg(format!("-I{}", proto_dir.display()));
        for flag in cflags {
            cmd.arg(flag);
        }
        cmd.arg(c_path);
        cmd.arg("-o");
        cmd.arg(&obj_path);

        let st = cmd.status().expect("failed to execute C compiler");
        assert!(st.success(), "C compilation failed for {}", c_path.display());
        objs.push(obj_path);
    }

    let archive = out_dir.join("libkbit_wl_proto.a");
    let _ = fs::remove_file(&archive);
    let mut ar_cmd = Command::new(&ar);
    ar_cmd.arg("rcs").arg(&archive);
    for obj in &objs {
        ar_cmd.arg(obj);
    }
    let st = ar_cmd.status().expect("failed to execute ar");
    assert!(st.success(), "ar failed to create libkbit_wl_proto.a");

    println!("cargo:rustc-link-search=native={}", out_dir.display());
    println!("cargo:rustc-link-lib=static=kbit_wl_proto");
}

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-env-changed=CC");
    println!("cargo:rerun-if-env-changed=AR");

    let out_dir = PathBuf::from(env::var("OUT_DIR").expect("OUT_DIR not set"));
    let proto_root = PathBuf::from(
        pkg_config(&["--variable=pkgdatadir", "wayland-protocols"])
            .unwrap_or_else(|| "/usr/share/wayland-protocols".to_string()),
    );

    let cflags: Vec<String> = pkg_config(&["--cflags", "wayland-client"])
        .map(|s| s.split_whitespace().map(str::to_string).collect())
        .unwrap_or_default();

    let c_files = generate_protocols(&out_dir, &proto_root);
    compile_static_lib(&out_dir, &c_files, &cflags);

    if let Some(libs) = pkg_config(&["--libs", "wayland-client", "wayland-cursor", "xkbcommon"]) {
        for tok in libs.split_whitespace() {
            if let Some(lib) = tok.strip_prefix("-l") {
                println!("cargo:rustc-link-lib={lib}");
            } else if let Some(dir) = tok.strip_prefix("-L") {
                println!("cargo:rustc-link-search=native={dir}");
            }
        }
    } else {
        println!("cargo:rustc-link-lib=wayland-client");
        println!("cargo:rustc-link-lib=wayland-cursor");
        println!("cargo:rustc-link-lib=xkbcommon");
    }
    println!("cargo:rustc-link-lib=m");
    println!("cargo:rustc-link-lib=dl");
}
