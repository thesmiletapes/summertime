use std::error::Error;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

const MACOS_TARGETS: [&str; 2] = ["aarch64-apple-darwin", "x86_64-apple-darwin"];
const BUNDLES: [&str; 2] = ["summertime.vst3", "summertime.clap"];

fn main() -> nice_plug_xtask::Result<()> {
    if std::env::args().nth(1).as_deref() == Some("universal-macos") {
        if let Err(err) = universal_macos() {
            eprintln!("error: {err}");
            std::process::exit(1);
        }
        return Ok(());
    }

    nice_plug_xtask::main()
}

fn universal_macos() -> Result<(), Box<dyn Error>> {
    let exe = std::env::current_exe()?;
    let target_dir = PathBuf::from("target");
    let bundled_dir = target_dir.join("bundled");

    for arch in MACOS_TARGETS {
        run_cmd(
            Command::new(&exe).args(["bundle", "summertime", "--release", "--target", arch]),
            "xtask bundle",
        )?;

        let arch_bundled = target_dir.join(arch).join("bundled");
        fs::create_dir_all(&arch_bundled)?;
        for bundle in BUNDLES {
            let src = bundled_dir.join(bundle);
            let dst = arch_bundled.join(bundle);
            if dst.exists() {
                fs::remove_dir_all(&dst)?;
            }
            copy_dir_all(&src, &dst)?;
        }
    }

    let universal_dir = target_dir.join("universal-macos");
    fs::create_dir_all(&universal_dir)?;

    for bundle in BUNDLES {
        let arm_bundle = target_dir
            .join("aarch64-apple-darwin")
            .join("bundled")
            .join(bundle);
        let x86_bundle = target_dir
            .join("x86_64-apple-darwin")
            .join("bundled")
            .join(bundle);
        let dst_bundle = universal_dir.join(bundle);

        if dst_bundle.exists() {
            fs::remove_dir_all(&dst_bundle)?;
        }
        copy_dir_all(&arm_bundle, &dst_bundle)?;

        let bin_rel = Path::new("Contents").join("MacOS").join("summertime");
        let arm_bin = arm_bundle.join(&bin_rel);
        let x86_bin = x86_bundle.join(&bin_rel);
        let dst_bin = dst_bundle.join(&bin_rel);

        run_cmd(
            Command::new("lipo")
                .arg("-create")
                .arg(&arm_bin)
                .arg(&x86_bin)
                .arg("-output")
                .arg(&dst_bin),
            "lipo",
        )?;

        run_cmd(
            Command::new("codesign")
                .args(["-s", "-", "--force", "--deep"])
                .arg(&dst_bundle),
            "codesign",
        )?;
    }

    Ok(())
}

fn run_cmd(cmd: &mut Command, name: &str) -> Result<(), Box<dyn Error>> {
    let status = cmd.status()?;
    if !status.success() {
        return Err(format!("{name} exited with {status}").into());
    }
    Ok(())
}

fn copy_dir_all(src: &Path, dst: &Path) -> std::io::Result<()> {
    fs::create_dir_all(dst)?;
    for entry in fs::read_dir(src)? {
        let entry = entry?;
        let ty = entry.file_type()?;
        let dst_path = dst.join(entry.file_name());
        if ty.is_dir() {
            copy_dir_all(&entry.path(), &dst_path)?;
        } else {
            fs::copy(entry.path(), dst_path)?;
        }
    }
    Ok(())
}
