fn main() {
    #[cfg(windows)]
    {
        println!("cargo:rerun-if-changed=icons-app/icon.ico");
        tauri_winres::WindowsResource::new()
            .set_icon("icons-app/icon.ico")
            .compile()
            .expect("Windows builds require the Weft application icon");
    }
}
