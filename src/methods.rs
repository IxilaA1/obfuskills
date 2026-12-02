use rusqlite::{params, Connection};
use std::path::Path;

const LANGS: &[&str] = &[
    "python", "javascript", "typescript", "c", "cpp", "csharp", "java", "go", "rust",
    "php", "ruby", "swift", "kotlin", "dart", "lua", "perl", "shell", "powershell",
    "assembly", "sql", "html", "css", "binary", "web", "game",
];

const CATEGORIES: &[&str] = &[
    "naming", "control-flow", "string-encoding", "dead-code", "virtualization",
    "packing", "anti-debug", "opaque-predicates", "instruction-substitution", "junk-code",
    "polymorphic", "metamorphic", "reflection", "whole-payload", "anti-decompilation",
    "environment-checks", "timing-resistance", "data-flow", "api-hashing", "import-hiding",
    "section-encryption", "entrypoint-obfuscation", "symbol-stripping", "constant-unfolding", "cfg-flattening",
];

const ENCODINGS: &[&str] = &[
    "base64", "hex", "xor", "rot13", "aes", "rc4", "zlib", "lzma", "custom",
];

const FLOWS: &[&str] = &[
    "flattened", "bogus-cfg", "opaque-branch", "loop-unroll", "inlined", "outlined",
];

pub fn open_db(path: &str) -> Result<Connection, String> {
    let conn = Connection::open(path).map_err(|e| e.to_string())?;
    ensure_schema(&conn)?;
    Ok(conn)
}

pub fn ensure_schema(conn: &Connection) -> Result<(), String> {
    conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS methods (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            lang TEXT NOT NULL,
            category TEXT NOT NULL,
            name TEXT NOT NULL,
            obf TEXT NOT NULL,
            deobf TEXT NOT NULL,
            difficulty INTEGER NOT NULL DEFAULT 1
        );
        CREATE INDEX IF NOT EXISTS idx_lang ON methods(lang);
        CREATE INDEX IF NOT EXISTS idx_cat ON methods(category);
        CREATE INDEX IF NOT EXISTS idx_lang_cat ON methods(lang, category);",
    )
    .map_err(|e| e.to_string())?;
    Ok(())
}

pub fn stats(db_path: &str) -> (i64, Vec<(String, i64)>) {
    let mut out = (0i64, Vec::new());
    if let Ok(conn) = open_db(db_path) {
        out.0 = conn.query_row("SELECT COUNT(*) FROM methods", [], |r| r.get(0)).unwrap_or(0);
        let mut stmt = conn
            .prepare("SELECT lang, COUNT(*) FROM methods GROUP BY lang ORDER BY COUNT(*) DESC")
            .unwrap();
        let rows = stmt.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?)));
        if let Ok(rows) = rows {
            for r in rows.flatten() {
                out.1.push(r);
            }
        }
    }
    out
}

pub fn gen_methods(db_path: &str, target: usize) -> Result<usize, String> {
    let conn = open_db(db_path)?;
    // clear existing
    conn.execute("DELETE FROM methods", []).map_err(|e| e.to_string())?;
    let tx = conn.unchecked_transaction().map_err(|e| e.to_string())?;
    let mut stmt = tx
        .prepare("INSERT INTO methods (lang, category, name, obf, deobf, difficulty) VALUES (?1,?2,?3,?4,?5,?6)")
        .map_err(|e| e.to_string())?;
    let mut inserted = 0usize;
    let per_combo = (target / (LANGS.len() * CATEGORIES.len())).max(1);
    for lang in LANGS {
        for cat in CATEGORIES {
            for i in 0..per_combo {
                if inserted >= target {
                    break;
                }
                let enc = ENCODINGS[i % ENCODINGS.len()];
                let flow = FLOWS[i % FLOWS.len()];
                let name = format!("{}_{}_{}_{}", lang, cat, enc, i);
                let obf = format!("{}:{}:{}", cat, enc, i);
                let deobf = format!("rev:{}:{}:{}", cat, enc, i);
                let diff = (i % 5 + 1) as i64;
                stmt.execute(params![lang, cat, name, obf, deobf, diff])
                    .map_err(|e| e.to_string())?;
                inserted += 1;
            }
            if inserted >= target {
                break;
            }
        }
        if inserted >= target {
            break;
        }
    }
    drop(stmt);
    tx.commit().map_err(|e| e.to_string())?;
    Ok(inserted)
}
