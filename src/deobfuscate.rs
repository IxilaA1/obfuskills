use std::fs;
use std::path::{Path, PathBuf};
use walkdir::WalkDir;

pub struct DeobfReport {
    pub file_count: usize,
    pub methods_worked: Vec<String>,
    pub files: Vec<String>,
}

pub fn process_path(src: &Path, out: &Path) -> Result<DeobfReport, String> {
    let mut report = DeobfReport { file_count: 0, methods_worked: Vec::new(), files: Vec::new() };
    let mut methods = std::collections::HashSet::new();
    if src.is_file() {
        process_file(src, out, src.parent().unwrap_or(src), &mut report, &mut methods);
    } else {
        for entry in WalkDir::new(src).into_iter().filter_map(|e| e.ok()) {
            if entry.file_type().is_file() {
                process_file(entry.path(), out, src, &mut report, &mut methods);
            }
        }
    }
    report.methods_worked = methods.into_iter().collect();
    report.methods_worked.sort();
    Ok(report)
}

fn process_file(f: &Path, out: &Path, base: &Path, report: &mut DeobfReport, methods: &mut std::collections::HashSet<String>) {
    let name = f.file_name().and_then(|n| n.to_str()).unwrap_or("");
    if name.ends_with(".map.json") { return; }
    let rel = f.strip_prefix(base).unwrap_or(f);
    let dst = out.join(rel);
    if let Some(p) = dst.parent() { let _ = fs::create_dir_all(p); }
    report.file_count += 1;
    let content = match fs::read_to_string(f) {
        Ok(c) => c,
        Err(_) => { let _ = fs::copy(f, &dst); return; }
    };
    let ext = f.extension().and_then(|e| e.to_str()).unwrap_or("");
    let mut recovered = content.clone();

    // payload decode
    if let Some(dec) = crate::payload::decode(&content) {
        recovered = dec;
        methods.insert("payload-base64".to_string());
        methods.insert("payload-zlib".to_string());
    }

    // string decode for python-style _dec('...')
    if recovered.contains("_dec(") {
        let re1 = regex::Regex::new(r#"_dec\("([A-Za-z0-9+/=]+)"\)"#).unwrap();
        let re2 = regex::Regex::new(r#"_dec\('([A-Za-z0-9+/=]+)'\)"#).unwrap();
        let mut new_s = recovered.clone();
        for cap in re1.captures_iter(&recovered) {
            let b64 = cap.get(1).unwrap().as_str();
            if let Ok(raw) = crate::base64::decode(b64) {
                if let Ok(s) = String::from_utf8(raw) {
                    new_s = new_s.replace(cap.get(0).unwrap().as_str(), &format!("\"{}\"", s));
                }
            }
        }
        for cap in re2.captures_iter(&recovered) {
            let b64 = cap.get(1).unwrap().as_str();
            if let Ok(raw) = crate::base64::decode(b64) {
                if let Ok(s) = String::from_utf8(raw) {
                    new_s = new_s.replace(cap.get(0).unwrap().as_str(), &format!("'{}'", s));
                }
            }
        }
        if new_s != recovered { methods.insert("string-decode".to_string()); }
        recovered = new_s;
    }

    // name recovery via map file
    let map_path = f.with_extension(format!("{}.map.json", ext));
    // actually map file is filename.map.json
    let map_path2 = PathBuf::from(format!("{}.map.json", f.display()));
    let mp = if map_path2.exists() { map_path2.clone() } else { map_path.clone() };
    if mp.exists() {
        if let Ok(m) = fs::read_to_string(&mp) {
            // parse simple json manually
            let rev = parse_simple_map(&m);
            if !rev.is_empty() {
                // replace longest obfuscated names first, with word boundaries
                let mut keys: Vec<&String> = rev.keys().collect();
                keys.sort_by_key(|k| std::cmp::Reverse(k.len()));
                for k in keys {
                    let v = &rev[k];
                    let pat = format!(r"\b{}\b", regex::escape(k));
                    let re = regex::Regex::new(&pat).unwrap();
                    recovered = re.replace_all(&recovered, v.as_str()).to_string();
                }
                methods.insert("name-recovery".to_string());
            }
        }
    }

    // JS string decode: String.fromCharCode(n,...) -> "..."
    if recovered.contains("String.fromCharCode(") {
        let re = regex::Regex::new(r"String\.fromCharCode\((\d+(?:,\s*\d+)*)\)").unwrap();
        let mut new_s = recovered.clone();
        for cap in re.captures_iter(&recovered) {
            let nums_str = cap.get(1).unwrap().as_str();
            let chars: String = nums_str.split(',')
                .filter_map(|n| n.trim().parse::<u32>().ok())
                .filter_map(char::from_u32)
                .collect();
            // determine quote style from surrounding? default double
            new_s = new_s.replace(cap.get(0).unwrap().as_str(), &format!("\"{}\"", chars));
        }
        if new_s != recovered { methods.insert("string-decode".to_string()); }
        recovered = new_s;
    }

    // cleanup injected helpers
    recovered = regex::Regex::new(r"_dec = lambda s: [^\n]*\n").unwrap().replace_all(&recovered, "").to_string();
    recovered = regex::Regex::new(r"def _junk_0\(x\):\n(?:    .*\n?)*").unwrap().replace_all(&recovered, "").to_string();

    let _ = fs::write(&dst, &recovered);
    report.files.push(dst.display().to_string());
}

fn parse_simple_map(s: &str) -> std::collections::HashMap<String, String> {
    // input: {"a":"b","c":"d"}
    let mut map = std::collections::HashMap::new();
    let re = regex::Regex::new(r#""([^"]+)"\s*:\s*"([^"]+)""#).unwrap();
    for cap in re.captures_iter(s) {
        map.insert(cap[2].to_string(), cap[1].to_string()); // reversed: value->key
    }
    map
}
