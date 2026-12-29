//! Puts the icon and the name into the exe.
fn main() {
    // Which state of the code this is, for the log.
    let git = std::process::Command::new("git").args(["describe", "--always", "--dirty"]).output().ok().filter(|o| o.status.success());
    println!("cargo:rustc-env=BUILD={}", git.map_or("no git".into(), |o| String::from_utf8_lossy(&o.stdout).trim().to_string()));
    println!("cargo:rerun-if-changed=.git/logs/HEAD");
    println!("cargo:rerun-if-changed=assets/sortiescope.ico");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let mut r = winresource::WindowsResource::new();
        r.set_icon("assets/sortiescope.ico").set("ProductName", "Sortiescope").set("FileDescription", "Sortiescope");
        r.compile().expect("Windows resources");
    }
}
