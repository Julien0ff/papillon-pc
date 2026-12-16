//! Donne son icône et son nom au programme Windows.

fn main() {
    println!("cargo::rerun-if-changed=build.rs");
    #[cfg(windows)]
    {
        const ICON: &str = "../../packaging/windows/papillon-pc.ico";
        println!("cargo::rerun-if-changed={ICON}");
        let mut resource = winresource::WindowsResource::new();
        resource
            .set_icon_with_id(ICON, "1")
            .set("ProductName", "Papillon PC")
            .set("FileDescription", "Papillon PC")
            .set("CompanyName", env!("CARGO_PKG_AUTHORS"));
        resource.compile().expect("ressources Windows");
    }
}
