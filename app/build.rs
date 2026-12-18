// Coloca o ícone no pluma.exe.
fn main() {
    println!("cargo:rerun-if-changed=icone.ico");
    #[cfg(windows)]
    {
        let mut resource = winresource::WindowsResource::new();
        resource.set_icon("icone.ico");
        resource.set("ProductName", "Pluma");
        resource.set("FileDescription", "Pluma - navegador leve");
        if let Err(error) = resource.compile() {
            println!("cargo:warning=o executável ficará sem ícone: {error}");
        }
    }
}
