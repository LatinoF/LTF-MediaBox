fn main() {
    println!("cargo:rerun-if-changed=assets/icon.ico");
    #[cfg(windows)]
    winresource::WindowsResource::new()
        .set_icon("assets/icon.ico")
        .set("ProductName", "LTF MediaBox")
        .set("FileDescription", "LTF MediaBox")
        .compile()
        .expect("embed the application icon");
}
