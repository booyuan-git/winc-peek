fn main() {
    #[cfg(windows)]
    {
        let mut res = winresource::WindowsResource::new();
        res.set_icon_with_id("assets/winc-peek.ico", "1");
        res.set("ProductName", "Winc Peek");
        res.set("FileDescription", "Winc Peek - Spacebar Quick Preview");
        res.set("CompanyName", "booyuan");
        res.set("LegalCopyright", "GPL-3.0-or-later");
        res.compile().expect("failed to embed Windows icon resource");
    }
}
