fn main() {
    #[cfg(windows)]
    {
        println!("cargo:rerun-if-changed=assets/contextwiz.ico");
        winresource::WindowsResource::new()
            .set_icon("assets/contextwiz.ico")
            .set("CompanyName", "BatchRouter")
            .set("ProductName", "ContextWiz")
            .set("FileDescription", "ContextWiz menu editor")
            .compile()
            .expect("Embed ContextWiz icon and version");
    }
}
