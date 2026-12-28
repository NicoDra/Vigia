fn main() {
    println!("cargo:rerun-if-changed=assets/ui");
    let mut icons = String::from("static IMAGES: &[&[u8]] = &[\n");
    for theme in ["light", "dark"] {
        for index in 0..22 {
            for scale in [100, 125, 150, 200] {
                icons.push_str(&format!("include_bytes!(concat!(env!(\"CARGO_MANIFEST_DIR\"),\"/assets/ui/{theme}-{index}-{scale}.png\")),\n"));
            }
        }
    }
    icons.push_str("];");
    std::fs::write(
        std::path::PathBuf::from(std::env::var_os("OUT_DIR").unwrap()).join("images.rs"),
        icons,
    )
    .unwrap();
    let icon = "brand/vigia/icons/vigia.ico";
    println!("cargo:rerun-if-changed={icon}");
    winresource::WindowsResource::new()
        .set_icon(icon)
        .set("ProductName", "Vigía")
        .set("FileDescription", "Vigía · Cuotas de IA")
        .append_rc_content(
            r#"
301 DIALOGEX 0,0,244,100
STYLE 0x80C808C0
CAPTION "Vigía"
FONT 9,"Segoe UI"
BEGIN
    LTEXT "Alias de la cuenta",302,10,9,224,12
    EDITTEXT 303,10,24,224,16,0x00810080
    LTEXT "Dejalo vacío para volver al nombre original.",304,10,46,224,18
    DEFPUSHBUTTON "Guardar",1,116,74,56,17
    PUSHBUTTON "Cancelar",2,178,74,56,17
END
"#,
        )
        .compile()
        .expect("Windows SDK: no se pudo incluir el icono de Vigía");
}
