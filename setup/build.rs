//! The installer to wrap comes from SORTIESCOPE_NSIS, see setup/build.sh.
fn main() {
    println!("cargo:rerun-if-env-changed=SORTIESCOPE_NSIS");
    println!("cargo:rerun-if-changed=../assets/sortiescope.ico");
    let nsis = std::env::var("SORTIESCOPE_NSIS").expect("set SORTIESCOPE_NSIS to the installer to wrap");
    assert!(std::path::Path::new(&nsis).is_file(), "SORTIESCOPE_NSIS: {nsis} not found");
    println!("cargo:rerun-if-changed={nsis}");
    winresource::WindowsResource::new().set_icon("../assets/sortiescope.ico").set("ProductName", "Sortiescope Setup").set("FileDescription", "Sortiescope Setup").compile().expect("the icon");
}
