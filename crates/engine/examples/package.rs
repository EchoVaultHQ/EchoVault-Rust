//! Run from the workspace root. Produces a new, unsigned local folder, never an upload.
use echovault_engine::{
    enhancement::{Result, digest},
    process::{Engine, Mode},
};
use std::{collections::BTreeSet, fs, path::Path, process::Command};

fn main() -> Result<()> {
    let root = Path::new("target").canonicalize()?;
    let engine = match (std::env::consts::OS, std::env::consts::ARCH) {
        ("windows", "x86_64") => "echovault-engine-win32-x64.exe",
        ("linux", "x86_64") => "echovault-engine-linux-x64",
        _ => return Err("unsupported target".into()),
    };
    let app = format!("echovault{}", std::env::consts::EXE_SUFFIX);
    let source = root.join("engine").join(engine);
    let stage = tempfile::tempdir_in(&root)?;
    let dir = stage.path();
    fs::create_dir(dir.join("engine"))?;
    let child = dir.join("engine").join(engine);
    if std::env::args().any(|s| s == "--fetch-pinned-engine") {
        let url = format!(
            "https://github.com/EchoVaultHQ/Echovault-Engine/releases/download/v0.1.0-beta.2/{engine}"
        );
        let status = Command::new("curl")
            .args([
                "--proto",
                "=https",
                "--proto-redir",
                "=https",
                "--max-time",
                "120",
                "-fsSL",
                &url,
                "-o",
            ])
            .arg(&child)
            .status()?;
        if !status.success() {
            return Err("engine download failed".into());
        }
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(&child, fs::Permissions::from_mode(0o755))?;
        }
    } else {
        fs::copy(source, &child)?;
    }
    let work = tempfile::tempdir_in(&root)?;
    // Engine::start verifies the exact byte count and platform digest before spawning.
    Engine::start(&child, work.path(), Mode::NullOutput)
        .map_err(|e| format!("engine verification failed {e:?}"))?
        .shutdown()
        .map_err(|_| "shutdown failed")?;
    let path = dir.join(&app);
    fs::copy(root.join("release").join(&app), &path)?;
    let tree = Command::new("cargo")
        .args([
            "tree",
            "--locked",
            "--offline",
            "-p",
            "echovault-desktop",
            "--features",
            "desktop",
            "--prefix",
            "none",
            "--format",
            "{p} {l}",
            "-e",
            "normal,build",
        ])
        .output()?;
    if !tree.status.success() {
        return Err("dependency review failed".into());
    }
    let mut output = String::from_utf8(tree.stdout)?;
    // The embedded sign-in module has a separate lockfile and target.
    if cfg!(windows) && std::env::var_os("ECHOVAULT_WASM_BINDGEN").is_some() {
        let login = Command::new("cargo")
            .args([
                "tree",
                "--frozen",
                "--manifest-path",
                "apps/apple-login/Cargo.toml",
                "--target",
                "wasm32-unknown-unknown",
                "--prefix",
                "none",
                "--format",
                "{p} {l}",
                "-e",
                "normal,build",
            ])
            .output()?;
        if !login.status.success() {
            return Err("sign-in dependency review failed".into());
        }
        output.push('\n');
        output.push_str(&String::from_utf8(login.stdout)?);
    }
    let packages = output
        .lines()
        .filter(|line| !line.trim().is_empty() && !line.starts_with("echovault-"))
        .map(|line| line.trim_end_matches(" (*)"))
        .collect::<BTreeSet<_>>();
    if packages.is_empty() || packages.iter().any(|p| p.split_whitespace().count() < 3) {
        return Err("missing dependency license metadata".into());
    }
    fs::write(
        dir.join("DEPENDENCIES.txt"),
        packages.into_iter().collect::<Vec<_>>().join("\n"),
    )?;
    fs::write(
        dir.join("NOTICE.txt"),
        concat!(
            "EchoVault 3 development build. Local evaluation only. No updater or installer.\nEchoVault Engine 0.1.0-beta.2 distributed separately by EchoVaultHQ. Redistribution and license review pending.\nBundled SQLite via libsqlite3-sys. See DEPENDENCIES.txt for Cargo license declarations.\n",
            "\nGeist 1.10.0\n",
            include_str!("../../../apps/desktop/assets/LICENSE-geist.txt"),
            "\nLucide Static 1.91.0\n",
            include_str!("../../../apps/desktop/assets/LICENSE-lucide.txt")
        ),
    )?;
    let mut hashes = String::new();
    for relative in [
        &app,
        &format!("engine/{engine}"),
        "NOTICE.txt",
        "DEPENDENCIES.txt",
    ] {
        let file = dir.join(relative);
        hashes.push_str(&format!("{}  {}\n", digest(&file)?, relative));
        println!("{relative} {} bytes", file.metadata()?.len());
    }
    fs::write(dir.join("SHA256SUMS"), hashes)?;
    let probe = Command::new(&path)
        .current_dir(work.path())
        .arg("--probe-offline")
        .output()?;
    if !probe.status.success() || !probe.stdout.starts_with(b"PASS offline") {
        return Err("packaged probe failed".into());
    }
    let out = root.join(format!(
        "EchoVault-3-{}-x64-{}",
        std::env::consts::OS,
        &digest(&path)?[..12]
    ));
    if out.try_exists()? {
        return Err("candidate already exists".into());
    }
    fs::rename(dir, &out)?;
    println!("PASS offline {}", out.display());
    Ok(())
}
