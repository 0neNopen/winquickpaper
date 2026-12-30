use std::{env, fs, io, path::PathBuf, process::Command};

fn main() -> io::Result<()> {
    println!("cargo:rerun-if-changed=assets");
    println!("cargo:rerun-if-env-changed=WindowsSdkDir");
    let root = env::var_os("WindowsSdkDir")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(r"C:\Program Files (x86)\Windows Kits\10"));
    let rc = fs::read_dir(root.join("bin"))
        .into_iter()
        .flatten()
        .flatten()
        .map(|dir| dir.path().join(r"x64\rc.exe"))
        .filter(|p| p.is_file())
        .max()
        .unwrap_or_else(|| "rc.exe".into());
    let out =
        PathBuf::from(env::var_os("OUT_DIR").ok_or_else(|| io::Error::other("OUT_DIR missing"))?)
            .join("app.res");
    if !Command::new(rc)
        .args(["/nologo", "/fo"])
        .arg(&out)
        .arg("assets/app.rc")
        .status()?
        .success()
    {
        return Err(io::Error::other("Windows SDK resource compilation failed"));
    }
    println!("cargo:rustc-link-arg=/MANIFEST:NO");
    println!("cargo:rustc-link-arg={}", out.display());
    Ok(())
}
