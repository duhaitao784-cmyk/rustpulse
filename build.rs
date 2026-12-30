fn main() -> std::io::Result<()> {
    println!("cargo:rerun-if-changed=assets/icons/rustpulse.ico");
    if std::env::var_os("CARGO_CFG_WINDOWS").is_some() {
        winresource::WindowsResource::new()
            .set_icon("assets/icons/rustpulse.ico")
            .set("ProductName", "RustPulse")
            .set("FileDescription", "RustPulse · 系统脉搏")
            .compile()?;
    }
    Ok(())
}
