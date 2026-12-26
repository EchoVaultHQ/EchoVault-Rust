//! Exercise a portable side-by-side install using only generated profiles.
use echovault_engine::enhancement::{Result, digest};
use std::{fs, path::Path, process::Command};

fn verify(dir: &Path) -> Result<()> {
    let manifest = fs::read_to_string(dir.join("SHA256SUMS"))?;
    let mut checked = 0;
    for line in manifest.lines() {
        let (expected, file) = line.split_once("  ").ok_or("manifest")?;
        if digest(&dir.join(file))? != expected {
            return Err("checksum mismatch".into());
        }
        checked += 1;
    }
    if checked != 4 {
        return Err("manifest count".into());
    }
    Ok(())
}
fn main() -> Result<()> {
    let package = std::env::args_os()
        .nth(1)
        .ok_or("provide the local package")?;
    let root = Path::new("target").canonicalize()?;
    let package = Path::new(&package).canonicalize()?;
    if !package.starts_with(&root) {
        return Err("expected package under target".into());
    }
    verify(&package)?;
    let dir = tempfile::tempdir_in(root)?;
    let legacy = dir.path().join("EchoVault-2.profile");
    let current = dir.path().join("EchoVault-3.profile");
    fs::write(&legacy, "original")?;
    fs::write(&current, "separate")?;
    let exe = format!("echovault{}", std::env::consts::EXE_SUFFIX);
    let engine = if cfg!(windows) {
        "engine/echovault-engine-win32-x64.exe"
    } else {
        "engine/echovault-engine-linux-x64"
    };
    let probe = |path: &Path| -> Result<bool> {
        let output = Command::new(path.join(&exe))
            .current_dir(dir.path())
            .arg("--probe-offline")
            .output()?;
        Ok(output.status.success() && output.stdout.starts_with(b"PASS offline"))
    };
    let staged = tempfile::tempdir_in(dir.path())?;
    fs::create_dir(staged.path().join("engine"))?;
    for file in [&exe, engine, "NOTICE.txt", "DEPENDENCIES.txt", "SHA256SUMS"] {
        fs::copy(package.join(file), staged.path().join(file))?;
    }
    verify(staged.path())?;
    assert!(probe(staged.path())?);
    fs::write(staged.path().join(engine), b"interrupted")?;
    assert!(verify(staged.path()).is_err());
    assert!(!probe(staged.path())?);
    assert!(probe(&package)?);
    staged.close()?;
    assert_eq!(fs::read(legacy)?, b"original");
    assert_eq!(fs::read(current)?, b"separate");
    println!(
        "PASS portable install, rejected truncated engine, original build reopened, staged folder removed, both sentinels intact"
    );
    Ok(())
}
