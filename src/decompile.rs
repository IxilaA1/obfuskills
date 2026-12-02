use object::{Object, ObjectSection, ObjectSymbol, ObjectSymbolTable};
use std::fs;
use std::path::{Path, PathBuf};
use walkdir::WalkDir;

pub fn detect_kind_pub(data: &[u8], ext: &str) -> String { detect_kind(data, ext) }
pub fn extract_strings_pub(data: &[u8]) -> Vec<String> { extract_strings(data) }

pub struct DecompileReport {
    pub files: usize,
    pub extracted: usize,
    pub errors: Vec<String>,
}

pub fn process_path(src: &Path, out: &Path) -> Result<DecompileReport, String> {
    fs::create_dir_all(out).map_err(|e| e.to_string())?;
    let mut report = DecompileReport { files: 0, extracted: 0, errors: Vec::new() };

    if src.is_file() {
        process_file(src, out, src.parent().unwrap_or(src), &mut report);
    } else {
        // baseline: deobfuscate source files (copies binaries too)
        if let Ok(dr) = crate::deobfuscate::process_path(src, out) {
            report.files += dr.file_count;
        }
        for entry in WalkDir::new(src).into_iter().filter_map(|e| e.ok()) {
            if entry.file_type().is_file() {
                let p = entry.path();
                let ext = p.extension().and_then(|e| e.to_str()).unwrap_or("").to_lowercase();
                if is_binary_ext(&ext) || is_archive_ext(&ext) {
                    process_file(p, out, src, &mut report);
                }
            }
        }
    }

    // write report
    let mut r = String::new();
    r.push_str(&format!("Decompile report\n===============\n"));
    r.push_str(&format!("Source: {}\nOutput: {}\n", src.display(), out.display()));
    r.push_str(&format!("Files processed: {}\nAssets extracted: {}\nErrors: {}\n\n", report.files, report.extracted, report.errors.len()));
    for e in &report.errors { r.push_str(&format!("  err: {}\n", e)); }
    let _ = fs::write(out.join("DECOMPILE_REPORT.txt"), r);
    Ok(report)
}

fn is_binary_ext(ext: &str) -> bool {
    matches!(ext, "exe"|"dll"|"so"|"dylib"|"bin"|"elf"|"o"|"obj"|"class"|"pyc"|"wasm")
}

fn is_archive_ext(ext: &str) -> bool {
    matches!(ext, "zip"|"7z"|"rar"|"tar"|"gz"|"tgz"|"pak"|"pck"|"unity"|"unity3d"|"bundle"|"assets"|"resource"|"resources"|"dat"|"bin")
}

fn is_source_ext(ext: &str) -> bool {
    matches!(ext, "py"|"js"|"ts"|"jsx"|"tsx"|"rs"|"c"|"h"|"cpp"|"cc"|"cxx"|"hpp"|"cs"|"java"|"go"|"php"|"rb"|"swift"|"kt"|"kts"|"dart"|"lua"|"sh"|"bash"|"ps1"|"sql"|"html"|"css"|"json"|"xml"|"yaml"|"yml"|"toml"|"md")
}

fn process_file(f: &Path, out: &Path, base: &Path, report: &mut DecompileReport) {
    report.files += 1;
    let data = match fs::read(f) {
        Ok(d) => d,
        Err(e) => { report.errors.push(format!("{}: {}", f.display(), e)); return; }
    };
    let rel = f.strip_prefix(base).unwrap_or(f);
    let stem = f.file_stem().and_then(|s| s.to_str()).unwrap_or("file");
    let extract_dir = out.join(format!("{}_extracted", rel.display().to_string().replace('/', "_").replace('\\', "_")));
    let _ = fs::create_dir_all(&extract_dir);

    let ext = f.extension().and_then(|e| e.to_str()).unwrap_or("").to_lowercase();

    // detect type
    let kind = detect_kind(&data, &ext);
    let mut meta = String::new();
    meta.push_str(&format!("File: {}\nSize: {} bytes\nDetected: {}\n", f.display(), data.len(), kind));

    // PE/ELF/Mach-O via object crate
    if let Ok(file) = object::File::parse(&data[..]) {
        meta.push_str(&format!("Architecture: {:?}\nEntry point: 0x{:x}\n", file.architecture(), file.entry()));
        meta.push_str("\nSections:\n");
        for sec in file.sections() {
            let name = sec.name().ok().unwrap_or("<unknown>");
            meta.push_str(&format!("  {} size={} addr=0x{:x}\n", name, sec.size(), sec.address()));
        }
        if let Some(symtab) = file.symbol_table() {
            meta.push_str("\nSymbols (first 200):\n");
            let mut n = 0;
            for sym in symtab.symbols() {
                if n >= 200 { break; }
                if let Ok(name) = sym.name() {
                    if !name.is_empty() {
                        meta.push_str(&format!("  {} @ 0x{:x}\n", name, sym.address()));
                        n += 1;
                    }
                }
            }
        }
        match file.imports() {
            Ok(imps) => {
                meta.push_str("\nImports:\n");
                let mut seen = std::collections::HashSet::new();
                for imp in imps {
                    let imp = match imp { Ok(i) => i, Err(_) => continue };
                    let lib = String::from_utf8_lossy(imp.library()).to_string();
                    let name = format!("{:?}", imp.name());
                    let key = format!("{}!{}", lib, name);
                    if seen.insert(key) {
                        meta.push_str(&format!("  {}!{}\n", lib, name));
                    }
                }
            }
            Err(_) => {}
        }
        match file.exports() {
            Ok(exps) => {
                meta.push_str("\nExports:\n");
                for e in exps {
                    let e = match e { Ok(x) => x, Err(_) => continue };
                    meta.push_str(&format!("  {:?}\n", e));
                }
            }
            Err(_) => {}
        }
    }

    // packer detection
    if data.windows(4).any(|w| w == b"UPX!") {
        meta.push_str("\nPacker: UPX detected\n");
    }

    // engine detection by magic
    let engine = detect_engine_magic(&data);
    if engine != "Unknown" {
        meta.push_str(&format!("\nGame engine hint: {}\n", engine));
    }

    let _ = fs::write(extract_dir.join("METADATA.txt"), &meta);

    // strings extraction
    let strings = extract_strings(&data);
    if !strings.is_empty() {
        let mut s = String::new();
        for st in &strings { s.push_str(st); s.push('\n'); }
        let _ = fs::write(extract_dir.join("strings.txt"), s);
    }

    // carve embedded assets
    let assets_dir = extract_dir.join("assets");
    let _ = fs::create_dir_all(&assets_dir);
    let carved = carve_assets(&data, &assets_dir);
    report.extracted += carved;

    // zip extraction if zip magic present
    if data.starts_with(b"PK\x03\x04") || data.windows(4).any(|w| w == b"PK\x03\x04") {
        // try to find a zip start
        if let Some(off) = find_magic(&data, b"PK\x03\x04") {
            let slice = &data[off..];
            let n = extract_zip(slice, &assets_dir.join("zip_extracted"));
            report.extracted += n;
        }
    }

    // write rebuild guide
    let guide = rebuild_guide(f, &kind, engine);
    let _ = fs::write(extract_dir.join("REBUILD.md"), guide);

    // if archive file, extract it
    if is_archive_ext(&ext) {
        let n = extract_archive_file(f, &extract_dir.join("archive_contents"));
        report.extracted += n;
    }

    report.extracted += 1; // the metadata/extract dir counts as one
}

fn detect_kind(data: &[u8], ext: &str) -> String {
    if data.len() >= 2 && &data[0..2] == b"MZ" { return "PE executable (.exe/.dll)".to_string(); }
    if data.len() >= 4 && &data[0..4] == b"\x7fELF" { return "ELF binary".to_string(); }
    if data.len() >= 4 && (&data[0..4] == b"\xfe\xed\xfa\xce" || &data[0..4] == b"\xce\xfa\xed\xfe" || &data[0..4] == b"\xfe\xed\xfa\xcf" || &data[0..4] == b"\xcf\xfa\xed\xfe") { return "Mach-O binary".to_string(); }
    if data.starts_with(b"PK\x03\x04") { return "ZIP archive".to_string(); }
    if data.starts_with(b"7z\xbc\xaf\x27\x1c") { return "7z archive".to_string(); }
    if data.starts_with(b"Rar!") { return "RAR archive".to_string(); }
    if data.starts_with(b"\x89PNG") { return "PNG image".to_string(); }
    if data.starts_with(b"\xff\xd8\xff") { return "JPEG image".to_string(); }
    if data.starts_with(b"GIF8") { return "GIF image".to_string(); }
    if data.starts_with(b"OggS") { return "OGG audio".to_string(); }
    if data.starts_with(b"fLaC") { return "FLAC audio".to_string(); }
    if data.starts_with(b"%PDF") { return "PDF document".to_string(); }
    if data.windows(6).any(|w| w == b"UnityFS") { return "Unity asset bundle".to_string(); }
    if data.starts_with(b"GDPC") { return "Godot PCK".to_string(); }
    if ext == "pck" { return "Godot/Unreal package".to_string(); }
    if is_source_ext(ext) { return format!("source code ({})", ext); }
    format!("unknown (ext={})", ext)
}

fn detect_engine_magic(data: &[u8]) -> &'static str {
    if data.windows(7).any(|w| w == b"UnityFS" || w == b"UnityRaw" || w == b"UnityWeb") { return "Unity"; }
    if data.starts_with(b"GDPC") { return "Godot"; }
    // Unreal pak magic
    if data.windows(4).any(|w| w == [0xe1,0x12,0x6f,0x5a]) { return "Unreal"; }
    "Unknown"
}

fn extract_strings(data: &[u8]) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    for &b in data {
        if b >= 0x20 && b < 0x7f {
            cur.push(b as char);
        } else {
            if cur.len() >= 4 { out.push(cur.clone()); }
            cur.clear();
        }
    }
    if cur.len() >= 4 { out.push(cur); }
    // UTF-16LE
    let mut cur = String::new();
    let mut i = 0;
    while i + 1 < data.len() {
        let c = data[i];
        let z = data[i+1];
        if z == 0 && c >= 0x20 && c < 0x7f {
            cur.push(c as char);
            i += 2;
        } else {
            if cur.len() >= 4 { out.push(cur.clone()); }
            cur.clear();
            i += 1;
        }
    }
    if cur.len() >= 4 { out.push(cur); }
    // dedup
    let mut seen = std::collections::HashSet::new();
    out.retain(|s| seen.insert(s.clone()));
    out
}

fn find_magic(data: &[u8], magic: &[u8]) -> Option<usize> {
    data.windows(magic.len()).position(|w| w == magic)
}

// Carver
fn carve_assets(data: &[u8], out_dir: &Path) -> usize {
    let sigs: Vec<(&[u8], &str)> = vec![
        (b"\x89PNG\r\n\x1a\n", "png"),
        (b"\xff\xd8\xff", "jpg"),
        (b"GIF87a", "gif"),
        (b"GIF89a", "gif"),
        (b"BM", "bmp"),
        (b"OggS", "ogg"),
        (b"fLaC", "flac"),
        (b"%PDF", "pdf"),
        (b"PK\x03\x04", "zip"),
        (b"7z\xbc\xaf\x27\x1c", "7z"),
        (b"Rar!", "rar"),
        (b"UnityFS", "unityfs"),
        (b"GDPC", "godot_pck"),
    ];
    let mut count = 0;
    // collect all candidate offsets
    let mut candidates: Vec<(usize, &'static str)> = Vec::new();
    for (sig, ext) in &sigs {
        let mut start = 0;
        while let Some(pos) = data[start..].windows(sig.len()).position(|w| w == *sig) {
            let off = start + pos;
            candidates.push((off, ext));
            start = off + 1;
        }
    }
    candidates.sort();
    // carve each
    for (idx, (off, ext)) in candidates.iter().enumerate() {
        // determine end
        let next = candidates.iter().skip(idx+1).map(|c| c.0).next().unwrap_or(data.len());
        let mut end = next.min(data.len());
        // format-specific end detection
        end = refine_end(data, *off, end, ext);
        if end <= *off { continue; }
        let chunk = &data[*off..end];
        if chunk.len() < 64 { continue; }
        if chunk.len() > 50 * 1024 * 1024 { continue; }
        // format-specific validity to reduce false positives
        if *ext == "bmp" {
            if chunk.len() < 14 { continue; }
            let sz = u32::from_le_bytes([chunk[2],chunk[3],chunk[4],chunk[5]]) as usize;
            if sz != 0 && sz != chunk.len() { continue; }
        }
        if (*ext == "unityfs" || *ext == "godot_pck") && chunk.len() < 1024 { continue; }
        if *ext == "zip" && chunk.len() < 64 { continue; }
        let fname = format!("carved_{:04}.{}", count, ext);
        if fs::write(out_dir.join(&fname), chunk).is_ok() {
            count += 1;
        }
    }
    count
}

fn refine_end(data: &[u8], off: usize, default_end: usize, ext: &str) -> usize {
    match ext {
        "png" => {
            // find IEND chunk: 00 00 00 00 49 45 4E 44 AE 42 60 82
            let needle = [0x49u8,0x45,0x4E,0x44,0xAE,0x42,0x60,0x82];
            if let Some(p) = data[off..].windows(needle.len()).position(|w| w == needle) {
                return (off + p + needle.len()).min(data.len());
            }
            default_end
        }
        "jpg" => {
            // find FFD9
            let mut i = off;
            while i + 1 < data.len().min(default_end) {
                if data[i] == 0xff && data[i+1] == 0xd9 {
                    return (i + 2).min(data.len());
                }
                i += 1;
            }
            default_end
        }
        "zip" => {
            // find end of central directory signature 50 4B 05 06
            let sig = [0x50u8,0x4b,0x05,0x06];
            if let Some(p) = data[off..].windows(sig.len()).position(|w| w == sig) {
                // EOCD is 22 bytes + comment
                let eocd = off + p;
                if eocd + 22 <= data.len() {
                    let comment_len = u16::from_le_bytes([data[eocd+20], data[eocd+21]]) as usize;
                    return (eocd + 22 + comment_len).min(data.len());
                }
            }
            default_end
        }
        "pdf" => {
            if let Some(p) = data[off..].windows(5).position(|w| w == b"%%EOF") {
                return off + p + 5;
            }
            default_end
        }
        "wav" | "riff" => {
            // RIFF size field at offset 4 (little-endian u32) + 8
            if off + 8 <= data.len() {
                let sz = u32::from_le_bytes([data[off+4],data[off+5],data[off+6],data[off+7]]) as usize;
                return (off + 8 + sz).min(data.len());
            }
            default_end
        }
        "ogg" => {
            // carve until next magic or cap 10MB
            default_end.min(off + 10*1024*1024)
        }
        _ => default_end,
    }
}

// ZIP extraction (basic)
fn extract_zip(data: &[u8], out_dir: &Path) -> usize {
    let _ = fs::create_dir_all(out_dir);
    // find central directory
    let eocd_sig = [0x50u8,0x4b,0x05,0x06];
    let cd_sig = [0x50u8,0x4b,0x01,0x02];
    // find EOCD
    let mut eocd_pos = None;
    // search from end
    let search_start = if data.len() > 65557 { data.len() - 65557 } else { 0 };
    for i in (search_start..data.len().saturating_sub(4)).rev() {
        if data[i..].starts_with(&eocd_sig) { eocd_pos = Some(i); break; }
    }
    let eocd_pos = match eocd_pos { Some(p) => p, None => return 0 };
    if eocd_pos + 22 > data.len() { return 0; }
    let cd_offset = u32::from_le_bytes([data[eocd_pos+16],data[eocd_pos+17],data[eocd_pos+18],data[eocd_pos+19]]) as usize;
    let cd_size = u32::from_le_bytes([data[eocd_pos+12],data[eocd_pos+13],data[eocd_pos+14],data[eocd_pos+15]]) as usize;
    let num_entries = u16::from_le_bytes([data[eocd_pos+10],data[eocd_pos+11]]) as usize;

    let mut count = 0;
    let mut pos = cd_offset;
    let cd_end = cd_offset + cd_size;
    for _ in 0..num_entries {
        if pos + 46 > data.len() { break; }
        if data[pos..].get(0..4) != Some(&cd_sig) { break; }
        let fname_len = u16::from_le_bytes([data[pos+28], data[pos+29]]) as usize;
        let extra_len = u16::from_le_bytes([data[pos+30], data[pos+31]]) as usize;
        let comment_len = u16::from_le_bytes([data[pos+32], data[pos+33]]) as usize;
        let method = u16::from_le_bytes([data[pos+10], data[pos+11]]);
        let comp_size = u32::from_le_bytes([data[pos+20],data[pos+21],data[pos+22],data[pos+23]]) as usize;
        let uncomp_size = u32::from_le_bytes([data[pos+24],data[pos+25],data[pos+26],data[pos+27]]) as usize;
        let lho = u32::from_le_bytes([data[pos+42],data[pos+43],data[pos+44],data[pos+45]]) as usize;
        let name = String::from_utf8_lossy(&data[pos+46..pos+46+fname_len]).to_string();
        // local header
        let lh_sig = [0x50u8,0x4b,0x03,0x04];
        if lho + 30 <= data.len() && data[lho..].starts_with(&lh_sig) {
            let lfname_len = u16::from_le_bytes([data[lho+26], data[lho+27]]) as usize;
            let lextra_len = u16::from_le_bytes([data[lho+28], data[lho+29]]) as usize;
            let data_offset = lho + 30 + lfname_len + lextra_len;
            let comp_data = &data[data_offset..data_offset+comp_size.min(data.len()-data_offset)];
            let out_path = out_dir.join(&name);
            if let Some(parent) = out_path.parent() { let _ = fs::create_dir_all(parent); }
            let result = match method {
                0 => {
                    if comp_data.len() >= uncomp_size { fs::write(&out_path, &comp_data[..uncomp_size]) } else { fs::write(&out_path, comp_data) }
                }
                8 => {
                    match miniz_oxide::inflate::decompress_to_vec(comp_data) {
                        Ok(raw) => fs::write(&out_path, raw),
                        Err(_) => { // try zlib
                            match miniz_oxide::inflate::decompress_to_vec_zlib(comp_data) {
                                Ok(raw) => fs::write(&out_path, raw),
                                Err(_) => continue,
                            }
                        }
                    }
                }
                _ => continue,
            };
            if result.is_ok() { count += 1; }
        }
        pos += 46 + fname_len + extra_len + comment_len;
        if pos >= cd_end { break; }
    }
    count
}

fn extract_archive_file(f: &Path, out_dir: &Path) -> usize {
    let ext = f.extension().and_then(|e| e.to_str()).unwrap_or("").to_lowercase();
    let _ = fs::create_dir_all(out_dir);
    if ext == "zip" {
        if let Ok(data) = fs::read(f) { return extract_zip(&data, out_dir); }
    }
    // try unzip tool for others
    let status = std::process::Command::new("unzip")
        .arg("-o").arg("-q").arg(f).arg("-d").arg(out_dir)
        .status();
    if status.map(|s| s.success()).unwrap_or(false) {
        // count files
        return walkdir::WalkDir::new(out_dir).into_iter().filter_map(|e| e.ok()).filter(|e| e.file_type().is_file()).count();
    }
    0
}

fn rebuild_guide(f: &Path, kind: &str, engine: &str) -> String {
    let mut g = String::new();
    g.push_str(&format!("# Rebuild guide for {}\n\n", f.display()));
    g.push_str(&format!("Detected type: {}\n", kind));
    if engine != "Unknown" { g.push_str(&format!("Game engine: {}\n", engine)); }
    g.push_str("\n## What was extracted\n");
    g.push_str("- METADATA.txt : binary metadata (arch, sections, imports, exports, symbols)\n");
    g.push_str("- strings.txt : extracted strings\n");
    g.push_str("- assets/ : carved embedded files (images, audio, archives, bundles)\n");
    g.push_str("- *_extracted/zip_extracted : extracted zip contents\n\n");
    g.push_str("## How to rebuild\n");
    g.push_str("1. Review METADATA.txt and strings.txt to understand the original.\n");
    g.push_str("2. Use the carved assets in assets/ as the original resources.\n");
    g.push_str("3. For source projects: recompile with the original toolchain (cargo build / python / node).\n");
    g.push_str("4. For compiled binaries: rebuilding the exact .exe requires the original source and compiler; this tool extracts everything needed to reconstruct it manually or with the original build scripts.\n");
    if engine == "Unity" {
        g.push_str("\n### Unity\n- Use AssetRipper or AssetStudio on the original game folder to get full assets.\n- Rebuild with Unity Editor using the extracted assets.\n");
    } else if engine == "Godot" {
        g.push_str("\n### Godot\n- Use gdsdecomp to decompile .pck, then open in Godot Editor.\n");
    } else if engine == "Unreal" {
        g.push_str("\n### Unreal\n- Use FModel/CUE4Parse to extract assets, then rebuild in Unreal Engine.\n");
    }
    g
}
