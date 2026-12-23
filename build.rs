fn main() {
    println!("cargo:rerun-if-changed=assets/sillon.ico");
    let mut res = winresource::WindowsResource::new();
    res.set_icon_with_id("assets/sillon.ico", "1");
    res.set("ProductName", "Sillon");
    res.set("FileDescription", "Sillon");
    res.compile().expect("compilation des ressources Windows");
}
