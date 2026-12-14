fn main() {
    // Embed the app icon into the EXE (Explorer / taskbar file icon).
    let icon = format!("{}/assets/logo.ico", env!("CARGO_MANIFEST_DIR"));
    winresource::WindowsResource::new()
        .set_icon(&icon)
        .compile()
        .expect("failed to compile icon resource");
}
