// Embed the Cultivation Orb icon resource into Vaal Value.exe on
// Windows, so Explorer, taskbar, Control Panel and installed apps all
// show it. Without this the exe has no icon of its own and Windows
// shows a blank/default icon outside shortcuts.
fn main() {
    #[cfg(windows)]
    {
        let mut res = winresource::WindowsResource::new();
        res.set_icon("../assets/icon.ico");
        res.set("ProductName", "Vaal Value");
        res.set("FileDescription", "Vaal Value");
        res.set("InternalName", "Vaal Value");
        res.set("OriginalFilename", "Vaal Value.exe");
        if let Err(e) = res.compile() {
            println!("cargo:warning=icon resource embedding failed: {e}");
        }
    }
    println!("cargo:rerun-if-changed=../assets/icon.ico");
}
