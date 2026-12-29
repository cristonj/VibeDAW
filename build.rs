fn main() -> std::io::Result<()> {
    println!("cargo:rerun-if-changed=build.rs");
    // A linked worktree may have older source timestamps than the last build.
    // Invalidate Vibe, but keep registry dependencies warm across checkouts.
    println!("cargo:rerun-if-env-changed=VIBE_WORKTREE");
    if let Ok(root) = std::env::var("VIBE_WORKTREE") {
        println!("cargo:rustc-env=VIBE_WORKTREE={root}");
    }
    #[cfg(windows)]
    windows_icon()?;
    Ok(())
}

#[cfg(windows)]
fn windows_icon() -> std::io::Result<()> {
    println!("cargo:rerun-if-changed=src/skin/vibe.ico");
    // Checking another system's code from Windows needs no Windows icon.
    if std::env::var_os("CARGO_CFG_WINDOWS").is_none() {
        return Ok(());
    }
    winresource::WindowsResource::new()
        .set_icon("src/skin/vibe.ico")
        .set("ProductName", "Vibe")
        .set("FileDescription", "Vibe desktop music studio")
        .set("OriginalFilename", "Vibe-Windows-x64.exe")
        .set("InternalName", "Vibe")
        .compile()
}
