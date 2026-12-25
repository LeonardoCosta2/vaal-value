// Embed the Cultivation Orb icon resource into Vaal Value.exe on
// Windows, so Explorer, taskbar, Control Panel and installed apps all
// show it. Without this the exe has no icon of its own and Windows
// shows a blank/default icon outside shortcuts.
fn main() {
    #[cfg(windows)]
    {
        let mut res = winresource::WindowsResource::new();
        res.set_icon("../assets/icon.ico");
        // Common Controls 6 visual styles: the native tray menu
        // gets the Windows themed light-gray hover highlight
        // like Exiled Exchange, instead of the classic unthemed
        // menu. No DPI settings here, winit owns DPI awareness.
        res.set_manifest(r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<assembly xmlns="urn:schemas-microsoft-com:asm.v1" manifestVersion="1.0">
  <dependency>
    <dependentAssembly>
      <assemblyIdentity type="win32" name="Microsoft.Windows.Common-Controls" version="6.0.0.0" processorArchitecture="*" publicKeyToken="6595b64144ccf1df" language="*"/>
    </dependentAssembly>
  </dependency>
</assembly>
"#);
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
