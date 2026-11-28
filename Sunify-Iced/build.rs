fn main() {
    println!("cargo:rerun-if-changed=assets/sunify.ico");
    #[cfg(windows)]
    {
        use std::path::PathBuf;
        use std::process::Command;

        let manifest_dir = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap());
        let ico_path = manifest_dir.join("assets").join("sunify.ico");
        if !ico_path.exists() {
            panic!("Missing icon file: {}", ico_path.display());
        }
        let out_dir = PathBuf::from(std::env::var("OUT_DIR").unwrap());
        let rc_path = out_dir.join("sunify.rc");
        let obj_path = out_dir.join("sunify_res.o");

        let ico_escaped = ico_path.to_string_lossy().replace('\\', "/");
        let rc_content = format!(
            "1 ICON \"{ico_escaped}\"\n\
1 VERSIONINFO\n\
FILEVERSION 3,0,0,0\n\
PRODUCTVERSION 3,0,0,0\n\
BEGIN\n\
  BLOCK \"StringFileInfo\"\n\
  BEGIN\n\
    BLOCK \"040904B0\"\n\
    BEGIN\n\
      VALUE \"FileDescription\", \"Sunify\"\n\
      VALUE \"ProductName\", \"Sunify\"\n\
      VALUE \"OriginalFilename\", \"sunify.exe\"\n\
      VALUE \"FileVersion\", \"3.0.0\"\n\
      VALUE \"ProductVersion\", \"3.0.0\"\n\
    END\n\
  END\n\
  BLOCK \"VarFileInfo\"\n\
  BEGIN\n\
    VALUE \"Translation\", 0x409, 1200\n\
  END\n\
END\n"
        );
        std::fs::write(&rc_path, rc_content).expect("Failed to write sunify.rc");

        let status = Command::new("windres")
            .args([
                "-O",
                "coff",
                "-i",
                rc_path.to_str().unwrap(),
                "-o",
                obj_path.to_str().unwrap(),
            ])
            .status()
            .expect("Failed to invoke windres");
        if !status.success() {
            panic!("windres failed with status: {status}");
        }
        println!("cargo:rustc-link-arg={}", obj_path.display());
    }
}
