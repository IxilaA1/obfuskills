use std::fs;
use std::path::Path;

#[derive(Debug, Clone)]
pub struct GameInfo {
    pub engine: &'static str,
    pub path: String,
}

pub fn detect_engine(path: &Path) -> GameInfo {
    let mut engine = "Unknown";
    if path.is_dir() {
        // check for Unity
        if path.join("UnityPlayer.dll").exists() || path.join("globalgamemanagers").exists() {
            engine = "Unity";
        } else if path.join("Binaries").exists() && path.join("Content").exists() {
            engine = "Unreal";
        } else if path.join("project.godot").exists() || has_pck(path) {
            engine = "Godot";
        } else if path.join("data.win").exists() {
            engine = "GameMaker";
        }
    } else {
        // check file extension / magic
        if let Ok(data) = fs::read(path) {
            if data.len() >= 4 {
                if &data[0..4] == b"PK\x03\x04" { engine = "ZipArchive (possibly Unity/Godot)"; }
            }
        }
    }
    GameInfo { engine, path: path.display().to_string() }
}

fn has_pck(path: &Path) -> bool {
    if let Ok(entries) = fs::read_dir(path) {
        for e in entries.flatten() {
            if e.path().extension().and_then(|x| x.to_str()) == Some("pck") {
                return true;
            }
        }
    }
    false
}

pub fn extract_assets(path: &Path, out: &Path) -> Result<String, String> {
    let info = detect_engine(path);
    let _ = fs::create_dir_all(out);
    // Write a report
    let report = format!(
        "Game Engine: {}\nPath: {}\nOutput: {}\n\nNote: Full extraction requires engine-specific tools.\nUnity -> AssetRipper/AssetStudio\nUnreal -> FModel/CUE4Parse/retoc\nGodot -> gdsdecomp\nGameMaker -> UndertaleModTool\nRen'Py -> rpycdec\n",
        info.engine, path.display(), out.display()
    );
    fs::write(out.join("EXTRACTION_REPORT.txt"), &report).map_err(|e| e.to_string())?;
    Ok(report)
}
