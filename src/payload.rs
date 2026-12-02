use crate::base64;

pub fn encode_python(source: &str) -> String {
    let compressed = miniz_oxide::deflate::compress_to_vec_zlib(source.as_bytes(), 9);
    let b64 = base64::encode(&compressed);
    format!("import base64,zlib\nexec(zlib.decompress(base64.b64decode('{}')))\n", b64)
}

pub fn encode_js(source: &str) -> String {
    let compressed = miniz_oxide::deflate::compress_to_vec_zlib(source.as_bytes(), 9);
    let b64 = base64::encode(&compressed);
    format!("var __z=require('zlib');eval(__z.inflateSync(Buffer.from('{}','base64')).toString());\n", b64)
}

pub fn encode(source: &str, lang: &str) -> String {
    match lang {
        "javascript" => encode_js(source),
        _ => encode_python(source),
    }
}

pub fn decode(source: &str) -> Option<String> {
    // python format
    let re = regex::Regex::new(r"base64\.b64decode\('([A-Za-z0-9+/=]+)'\)").ok()?;
    for cap in re.captures_iter(source) {
        let b64 = cap.get(1)?.as_str();
        if let Ok(raw) = base64::decode(b64) {
            if let Ok(out) = miniz_oxide::inflate::decompress_to_vec_zlib(&raw) {
                if let Ok(s) = String::from_utf8(out) { return Some(s); }
            }
        }
    }
    // js format
    let re2 = regex::Regex::new(r"Buffer\.from\('([A-Za-z0-9+/=]+)','base64'\)").ok()?;
    for cap in re2.captures_iter(source) {
        let b64 = cap.get(1)?.as_str();
        if let Ok(raw) = base64::decode(b64) {
            if let Ok(out) = miniz_oxide::inflate::decompress_to_vec_zlib(&raw) {
                if let Ok(s) = String::from_utf8(out) { return Some(s); }
            }
        }
    }
    None
}
