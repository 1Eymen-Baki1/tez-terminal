fn main() {
    println!("cargo:rerun-if-changed=assets/tez.rc");
    println!("cargo:rerun-if-changed=assets/tez.ico");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        embed_resource::compile("assets/tez.rc", embed_resource::NONE)
            .manifest_optional()
            .unwrap();

        // Hızlı konsol katmanı exe'nin yanında durmalı.
        // OUT_DIR = target/<profil>/build/tez-xxxx/out
        println!("cargo:rerun-if-changed=conpty");
        let out = std::path::PathBuf::from(std::env::var_os("OUT_DIR").unwrap());
        let bin = out.ancestors().nth(3).unwrap();
        for f in ["conpty.dll", "OpenConsole.exe"] {
            // Tez açıkken derlenirse dosya kilitlidir; eskisi zaten aynı.
            if let Err(e) = std::fs::copy(format!("conpty/{f}"), bin.join(f)) {
                println!("cargo:warning={f} kopyalanamadı: {e}");
            }
        }
    }
}
