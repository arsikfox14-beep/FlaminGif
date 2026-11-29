fn main() {
    #[cfg(windows)]
    {
        let mut res = winres::WindowsResource::new();
        res.set_icon("assets/icon.ico");
        res.set("ProductName", "FlaminGif RS");
        res.set("FileDescription", "FlaminGif RS");
        res.set("ProductVersion", "1.4");
        res.set("FileVersion", "1.4");
        res.set("OriginalFilename", "FlaminGif-RS.exe");
        if let Err(err) = res.compile() {
            eprintln!("winres: {}", err);
        }
    }
}
