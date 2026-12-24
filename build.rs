fn main() {
    if std::env::var("CARGO_CFG_TARGET_OS").unwrap_or_default() == "windows" {
        let mut res = winres::WindowsResource::new();
        res.set("ProductName", "MemScope Pro");
        res.set(
            "FileDescription",
            "System Memory & Hardware Monitor Utility",
        );
        res.set("CompanyName", "Lin Ming-Wei");
        res.set("LegalCopyright", "Copyright (c) 2026 Lin Ming-Wei");
        res.set("OriginalFilename", "memscope_pro.exe");
        res.set_icon("app_icon.ico");
        res.compile().unwrap();
    }
}
