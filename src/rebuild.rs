use std::fs;
use std::path::Path;
use std::process::Command;

pub fn process_path(src: &Path, out: &Path) -> Result<String, String> {
    fs::create_dir_all(out).map_err(|e| e.to_string())?;
    let mut report = String::new();
    report.push_str(&format!("Rebuild report\n==============\nSource: {}\nOutput: {}\n\n", src.display(), out.display()));

    // Rust project
    if src.join("Cargo.toml").exists() {
        report.push_str("Detected: Rust (Cargo.toml)\n");
        let outp = Command::new("cargo").args(["build", "--release"]).current_dir(src).output();
        match outp {
            Ok(o) if o.status.success() => {
                // find binary
                let bin_dir = src.join("target/release");
                if bin_dir.exists() {
                    for e in fs::read_dir(&bin_dir).into_iter().flatten().flatten() {
                        let p = e.path();
                        let fnm = p.file_name().unwrap().to_string_lossy();
                        if p.is_file() && !fnm.starts_with('.') && (p.extension().is_none() || p.extension().and_then(|e| e.to_str()) == Some("exe")) && !fnm.ends_with(".d") {
                            let dst = out.join(p.file_name().unwrap());
                            let _ = fs::copy(&p, &dst);
                            report.push_str(&format!("Built binary: {}\n", dst.display()));
                        }
                    }
                }
                report.push_str("Cargo build succeeded.\n");
            }
            Ok(o) => {
                report.push_str(&format!("Cargo build failed (exit {}).\n", o.status.code().unwrap_or(-1)));
                report.push_str(&String::from_utf8_lossy(&o.stderr));
            }
            Err(e) => report.push_str(&format!("Cargo not available: {}.\n", e)),
        }
    }
    // Node project
    else if src.join("package.json").exists() {
        report.push_str("Detected: Node.js (package.json)\n");
        let _ = Command::new("npm").args(["install"]).current_dir(src).status();
        let status = Command::new("npm").args(["run", "build"]).current_dir(src).status();
        match status {
            Ok(s) if s.success() => report.push_str("npm build succeeded.\n"),
            Ok(s) => report.push_str(&format!("npm build failed (exit {}).\n", s.code().unwrap_or(-1))),
            Err(e) => report.push_str(&format!("npm not available: {}.\n", e)),
        }
        // copy dist/build
        for d in ["dist", "build", "out"] {
            let p = src.join(d);
            if p.exists() { copy_dir(&p, &out.join(d)); report.push_str(&format!("Copied {}.\n", d)); }
        }
    }
    // Python project
    else if src.join("setup.py").exists() || src.join("pyproject.toml").exists() || src.join("main.py").exists() {
        report.push_str("Detected: Python project\n");
        // syntax check
        let mut ok = true;
        for entry in walkdir::WalkDir::new(src).into_iter().filter_map(|e| e.ok()) {
            if entry.path().extension().and_then(|x| x.to_str()) == Some("py") {
                let st = Command::new("python").args(["-m", "py_compile", entry.path().to_str().unwrap()]).status();
                if !st.map(|s| s.success()).unwrap_or(false) { ok = false; }
            }
        }
        if ok { report.push_str("All Python files compile (py_compile OK).\n"); }
        else { report.push_str("Some Python files failed py_compile.\n"); }
        // copy source
        copy_dir(src, out);
        report.push_str("Source copied to output.\n");
    }
    // Generic: copy everything
    else {
        report.push_str("No recognized build system. Copying all files.\n");
        copy_dir(src, out);
        report.push_str("Files copied. Manual rebuild required; see extracted METADATA.txt / REBUILD.md.\n");
    }

    // write report
    let _ = fs::write(out.join("REBUILD_REPORT.txt"), &report);
    Ok(report)
}

fn copy_dir(src: &Path, dst: &Path) {
    let _ = fs::create_dir_all(dst);
    if let Ok(entries) = fs::read_dir(src) {
        for e in entries.flatten() {
            let p = e.path();
            let name = e.file_name();
            let target = dst.join(&name);
            if p.is_dir() {
                copy_dir(&p, &target);
            } else {
                let _ = fs::copy(&p, &target);
            }
        }
    }
}
