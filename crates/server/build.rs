// Windows only: puts the shield icon in the exe (Explorer, taskbar, Alt+Tab).
fn main() {
    println!("cargo:rerun-if-changed=assets/hush.rc");
    println!("cargo:rerun-if-changed=assets/hush.ico");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        embed_resource::compile("assets/hush.rc", embed_resource::NONE)
            .manifest_optional()
            .expect("ícone do exe");
    }
}
