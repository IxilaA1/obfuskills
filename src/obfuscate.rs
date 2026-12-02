use std::fs;
use std::path::Path;

pub fn detect_language(path: &Path) -> Option<&'static str> {
    let ext = path.extension()?.to_str()?.to_lowercase();
    match ext.as_str() {
        "py" => Some("python"),
        "js" | "ts" | "jsx" | "tsx" | "mjs" => Some("javascript"),
        "rs" => Some("rust"),
        "c" | "h" => Some("c"),
        "cpp" | "cc" | "cxx" | "hpp" => Some("cpp"),
        "cs" => Some("csharp"),
        "java" => Some("java"),
        "go" => Some("go"),
        "php" => Some("php"),
        "rb" => Some("ruby"),
        "swift" => Some("swift"),
        "kt" | "kts" => Some("kotlin"),
        "dart" => Some("dart"),
        "lua" => Some("lua"),
        "sh" | "bash" => Some("shell"),
        "ps1" => Some("powershell"),
        "sql" => Some("sql"),
        "html" | "css" => Some("web"),
        "exe" | "dll" | "so" | "dylib" | "bin" => Some("binary"),
        _ => None,
    }
}

fn strip_strings(s: &str) -> String {
    // remove contents of single/double quoted strings
    let mut out = String::with_capacity(s.len());
    let mut chars = s.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '"' || c == '\'' {
            out.push(c);
            // skip until closing quote
            while let Some(&nc) = chars.peek() {
                chars.next();
                if nc == '\\' { chars.next(); continue; }
                if nc == c { break; }
            }
            out.push(c);
        } else {
            out.push(c);
        }
    }
    out
}

pub fn obfuscate_python(src: &str) -> (String, std::collections::HashMap<String, String>) {
    use regex::Regex;
    let mut mapping = std::collections::HashMap::new();
    let id_re = Regex::new(r"\b([a-zA-Z_][a-zA-Z0-9_]*)\b").unwrap();
    let code_only = strip_strings(src);
    let mut names: Vec<String> = Vec::new();
    let mut seen = std::collections::HashSet::new();
    for cap in id_re.captures_iter(&code_only) {
        let w = cap[1].to_string();
        if !is_py_keyword(&w) && !is_py_builtin(&w) && !seen.contains(&w) {
            seen.insert(w.clone());
            names.push(w);
        }
    }
    for (i, n) in names.iter().enumerate() {
        mapping.insert(n.clone(), format!("_O{}", i));
    }
    let mut out = src.to_string();
    let mut sorted: Vec<&String> = names.iter().collect();
    sorted.sort_by_key(|s| std::cmp::Reverse(s.len()));
    for n in sorted {
        let r = &mapping[n];
        let re = Regex::new(&format!(r"\b{}\b", regex::escape(n))).unwrap();
        out = re.replace_all(&out, r.as_str()).to_string();
    }
    let str_re = Regex::new(r#""([^"\\]*)""#).unwrap();
    out = str_re.replace_all(&out, |caps: &regex::Captures| {
        let s = &caps[1];
        let b64 = crate::base64::encode(s.as_bytes());
        format!("_dec(\"{}\")", b64)
    }).to_string();
    let str_re2 = Regex::new(r#"'([^'\\]*)'"#).unwrap();
    out = str_re2.replace_all(&out, |caps: &regex::Captures| {
        let s = &caps[1];
        let b64 = crate::base64::encode(s.as_bytes());
        format!("_dec('{}')", b64)
    }).to_string();
    out = format!("_dec = lambda s: __import__('base64').b64decode(s).decode('utf-8')\n{}", out);
    (out, mapping)
}

pub fn obfuscate_js(src: &str) -> (String, std::collections::HashMap<String, String>) {
    use regex::Regex;
    let mut mapping = std::collections::HashMap::new();
    let id_re = Regex::new(r"\b([a-zA-Z_$][a-zA-Z0-9_$]*)\b").unwrap();
    let code_only = strip_strings(src);
    let mut names: Vec<String> = Vec::new();
    let mut seen = std::collections::HashSet::new();
    for cap in id_re.captures_iter(&code_only) {
        let w = cap[1].to_string();
        if !is_js_keyword(&w) && !is_js_builtin(&w) && !seen.contains(&w) {
            seen.insert(w.clone());
            names.push(w);
        }
    }
    for (i, n) in names.iter().enumerate() {
        mapping.insert(n.clone(), format!("_O{}", i));
    }
    let mut out = src.to_string();
    let mut sorted: Vec<&String> = names.iter().collect();
    sorted.sort_by_key(|s| std::cmp::Reverse(s.len()));
    for n in sorted {
        let r = &mapping[n];
        let re = Regex::new(&format!(r"\b{}\b", regex::escape(n))).unwrap();
        out = re.replace_all(&out, r.as_str()).to_string();
    }
    let str_re = Regex::new(r#""([^"\\]*)""#).unwrap();
    out = str_re.replace_all(&out, |caps: &regex::Captures| {
        let s = &caps[1];
        let codes: Vec<String> = s.chars().map(|c| (c as u32).to_string()).collect();
        format!("String.fromCharCode({})", codes.join(","))
    }).to_string();
    (out, mapping)
}

pub fn obfuscate_text(content: &str, lang: &str) -> (String, std::collections::HashMap<String, String>) {
    match lang {
        "python" => obfuscate_python(content),
        "javascript" => obfuscate_js(content),
        _ => (content.to_string(), std::collections::HashMap::new()),
    }
}

pub fn process_path(src: &Path, out: &Path, payload: bool) -> Result<ObfReport, String> {
    use walkdir::WalkDir;
    let mut report = ObfReport { files: 0, errors: Vec::new() };
    if src.is_file() {
        process_file(src, out, src.parent().unwrap_or(src), payload, &mut report);
    } else {
        for entry in WalkDir::new(src).into_iter().filter_map(|e| e.ok()) {
            if entry.file_type().is_file() {
                process_file(entry.path(), out, src, payload, &mut report);
            }
        }
    }
    Ok(report)
}

fn process_file(f: &Path, out: &Path, base: &Path, payload: bool, report: &mut ObfReport) {
    let rel = f.strip_prefix(base).unwrap_or(f);
    let dst = out.join(rel);
    if let Some(parent) = dst.parent() { let _ = std::fs::create_dir_all(parent); }
    let ext = f.extension().and_then(|e| e.to_str()).unwrap_or("");
    let lang = detect_language(f);
    if lang.is_none() {
        let _ = std::fs::copy(f, &dst);
        return;
    }
    let content = match std::fs::read_to_string(f) {
        Ok(c) => c,
        Err(e) => { report.errors.push(format!("{}: {}", f.display(), e)); return; }
    };
    let (mut new_content, mapping) = obfuscate_text(&content, lang.unwrap());
    if payload {
        new_content = crate::payload::encode(&new_content, lang.unwrap());
    }
    if std::fs::write(&dst, &new_content).is_ok() {
        report.files += 1;
        if !mapping.is_empty() {
            let map_path = std::path::PathBuf::from(format!("{}.map.json", dst.display()));
            let mut json = String::from("{");
            let mut first = true;
            for (k, v) in &mapping {
                if !first { json.push(','); }
                first = false;
                json.push_str(&format!("\"{}\":\"{}\"", escape_json(k), escape_json(v)));
            }
            json.push('}');
            let _ = std::fs::write(&map_path, json);
        }
    } else {
        report.errors.push(format!("write failed: {}", dst.display()));
    }
}

#[derive(serde::Serialize)]
pub struct ObfReport {
    pub files: usize,
    pub errors: Vec<String>,
}

fn escape_json(s: &str) -> String {
    s.replace('\\', "\\\\").replace('"', "\\\"")
}

fn is_py_keyword(w: &str) -> bool {
    matches!(w, "and"|"as"|"assert"|"async"|"await"|"break"|"class"|"continue"|"def"|"del"|"elif"|"else"|"except"|"finally"|"for"|"from"|"global"|"if"|"import"|"in"|"is"|"lambda"|"nonlocal"|"not"|"or"|"pass"|"raise"|"return"|"try"|"while"|"with"|"yield"|"True"|"False"|"None")
}

fn is_py_builtin(w: &str) -> bool {
    matches!(w, "os"|"append"|"extend"|"insert"|"remove"|"pop"|"clear"|"index"|"count"|"sort"|"reverse"|"copy"|"strip"|"lstrip"|"rstrip"|"split"|"rsplit"|"join"|"replace"|"format"|"upper"|"lower"|"title"|"capitalize"|"startswith"|"endswith"|"find"|"rfind"|"read"|"write"|"close"|"get"|"set"|"update"|"keys"|"values"|"items"|"add"|"discard"|"union"|"intersection"|"difference"|"encode"|"decode"|"readline"|"readlines"|"writelines"|"flush"|"seek"|"tell"|"truncate"|"sys"|"re"|"json"|"base64"|"zlib"|"math"|"random"|"time"|"datetime"|"collections"|"itertools"|"functools"|"typing"|"pathlib"|"io"|"subprocess"|"shutil"|"glob"|"hashlib"|"uuid"|"copy"|"pickle"|"struct"|"array"|"ctypes"|"threading"|"multiprocessing"|"asyncio"|"socket"|"http"|"urllib"|"html"|"xml"|"csv"|"configparser"|"logging"|"unittest"|"pdb"|"traceback"|"warnings"|"abc"|"enum"|"dataclasses"|"contextlib"|"decimal"|"fractions"|"statistics"|"string"|"textwrap"|"unicodedata"|"codecs"|"locale"|"gettext"|"argparse"|"getopt"|"readline"|"rlcompleter"|"site"|"sysconfig"|"builtins"|"__name__"|"__main__"|"__file__"|"__doc__"|"print"|"len"|"range"|"str"|"int"|"float"|"list"|"dict"|"set"|"tuple"|"bool"|"bytes"|"bytearray"|"open"|"input"|"type"|"object"|"super"|"property"|"staticmethod"|"classmethod"|"isinstance"|"issubclass"|"hasattr"|"getattr"|"setattr"|"delattr"|"callable"|"iter"|"next"|"map"|"filter"|"zip"|"enumerate"|"sorted"|"reversed"|"sum"|"min"|"max"|"abs"|"round"|"pow"|"divmod"|"hex"|"oct"|"bin"|"chr"|"ord"|"repr"|"format"|"vars"|"dir"|"globals"|"locals"|"eval"|"exec"|"compile"|"__import__")
}

fn is_js_keyword(w: &str) -> bool {
    matches!(w, "break"|"case"|"catch"|"class"|"const"|"continue"|"debugger"|"default"|"delete"|"do"|"else"|"export"|"extends"|"finally"|"for"|"function"|"if"|"import"|"in"|"instanceof"|"new"|"return"|"super"|"switch"|"this"|"throw"|"try"|"typeof"|"var"|"void"|"while"|"with"|"yield"|"let"|"static"|"async"|"await"|"null"|"true"|"false"|"undefined")
}

fn is_js_builtin(w: &str) -> bool {
    matches!(w, "console"|"log"|"warn"|"error"|"info"|"debug"|"trace"|"dir"|"table"|"time"|"timeEnd"|"assert"|"clear"|"count"|"group"|"groupEnd"|"require"|"main"|"exports"|"module"|"length"|"push"|"pop"|"shift"|"unshift"|"slice"|"splice"|"concat"|"join"|"split"|"replace"|"match"|"search"|"test"|"exec"|"toString"|"valueOf"|"hasOwnProperty"|"forEach"|"map"|"filter"|"reduce"|"find"|"findIndex"|"includes"|"indexOf"|"lastIndexOf"|"every"|"some"|"sort"|"reverse"|"keys"|"values"|"entries"|"process"|"require"|"module"|"exports"|"Buffer"|"global"|"window"|"document"|"Math"|"JSON"|"Date"|"Array"|"Object"|"String"|"Number"|"Boolean"|"RegExp"|"Error"|"Promise"|"Map"|"Set"|"Symbol"|"Proxy"|"Reflect"|"parseInt"|"parseFloat"|"isNaN"|"isFinite"|"encodeURI"|"decodeURI"|"encodeURIComponent"|"decodeURIComponent"|"setTimeout"|"setInterval"|"clearTimeout"|"clearInterval"|"fetch"|"URL"|"URLSearchParams"|"FormData"|"Headers"|"Request"|"Response"|"localStorage"|"sessionStorage"|"location"|"navigator"|"history"|"alert"|"confirm"|"prompt")
}
