//! Puts the icon into the program on Windows, where the window looks for number 1.

fn main() {
    println!("cargo:rerun-if-changed=assets/ourania.ico");
    if std::env::var("CARGO_CFG_WINDOWS").is_ok() {
        embed_resource::compile("assets/ourania.rc", embed_resource::NONE).manifest_optional().expect("the icon is built in");
    }
}
