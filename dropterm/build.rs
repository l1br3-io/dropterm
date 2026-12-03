//! The Windows resource step (windows-release, P70): the tray icon
//! and the version info into `dropterm.exe`. Off the Windows target
//! the script does nothing — the Linux build gains no resource step
//! and no crate. The resource script is written into `OUT_DIR` (the
//! icon by absolute path; the version block from the
//! `CARGO_PKG_VERSION_*` variables) and compiled with the same
//! `embed-resource` call shape the toolkit uses
//! (`gpui-pre-0.3.12/build.rs`).

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    println!(
        "cargo:rerun-if-changed={}",
        std::path::Path::new("../res/icons/dropterm.ico").display()
    );
    let manifest_dir = std::path::PathBuf::from(
        std::env::var("CARGO_MANIFEST_DIR").expect("cargo sets CARGO_MANIFEST_DIR"),
    );
    // The icons sit at the workspace root, one level above the
    // package's manifest dir — the same `../res` read the pins use.
    // Forward slashes: windres and rc.exe both read them, and no
    // canonicalized `\\?\` prefix sneaks into the script.
    let icon = manifest_dir
        .join("../res/icons/dropterm.ico")
        .display()
        .to_string()
        .replace('\\', "/");
    let major =
        std::env::var("CARGO_PKG_VERSION_MAJOR").expect("cargo sets CARGO_PKG_VERSION_MAJOR");
    let minor =
        std::env::var("CARGO_PKG_VERSION_MINOR").expect("cargo sets CARGO_PKG_VERSION_MINOR");
    let patch =
        std::env::var("CARGO_PKG_VERSION_PATCH").expect("cargo sets CARGO_PKG_VERSION_PATCH");
    let version = format!("{major}.{minor}.{patch}");
    let script = format!(
        "1 ICON \"{icon}\"\n\
         1 VERSIONINFO\n\
         FILEVERSION {major},{minor},{patch},0\n\
         PRODUCTVERSION {major},{minor},{patch},0\n\
         BEGIN\n\
         \x20 BLOCK \"StringFileInfo\"\n\
         \x20 BEGIN\n\
         \x20   BLOCK \"040904B0\"\n\
         \x20   BEGIN\n\
         \x20     VALUE \"FileDescription\", \"DropTerm\"\n\
         \x20     VALUE \"FileVersion\", \"{version}\"\n\
         \x20     VALUE \"ProductName\", \"DropTerm\"\n\
         \x20     VALUE \"ProductVersion\", \"{version}\"\n\
         \x20   END\n\
         \x20 END\n\
         \x20 BLOCK \"VarFileInfo\"\n\
         \x20 BEGIN\n\
         \x20   VALUE \"Translation\", 0x409, 1200\n\
         \x20 END\n\
         END\n"
    );
    let out_dir = std::path::PathBuf::from(std::env::var("OUT_DIR").expect("cargo sets OUT_DIR"));
    let rc = out_dir.join("dropterm.rc");
    std::fs::write(&rc, script).unwrap_or_else(|err| panic!("write {}: {err}", rc.display()));
    // On a Windows target the resource must compile: a missing
    // toolchain is a hard error, not a silent skip (the toolkit's
    // own posture, one crate down). The gate above is the runtime
    // `CARGO_CFG_TARGET_OS`, the toolkit's own gate: cargo compiles
    // build scripts with the host's cfg, so no `#[cfg]` here can
    // follow the invocation's target — and the build dependency is
    // declared ungated to match (see the manifest's table note).
    embed_resource::compile(&rc, embed_resource::NONE)
        .manifest_required()
        .unwrap_or_else(|err| panic!("compile {}: {err}", rc.display()));
}
