fn main() {
    // exe file icon (GNU toolchain)
    if std::env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("gnu") {
        let dir = std::env::var("CARGO_MANIFEST_DIR").unwrap();
        println!("cargo:rustc-link-arg-bins={dir}/icon.res.o");
        // The bundled Rust linker does not always search the MinGW import libraries.
        if let Ok(result) = std::process::Command::new("gcc")
            .arg("-print-file-name=libdwmapi.a").output()
        {
            let library = std::path::PathBuf::from(String::from_utf8_lossy(&result.stdout).trim());
            if library.is_file() {
                let out = std::path::PathBuf::from(std::env::var_os("OUT_DIR").unwrap());
                std::fs::copy(library, out.join("libdwmapi.a")).unwrap();
                println!("cargo:rustc-link-search=native={}", out.display());
            }
        }
    }
}
