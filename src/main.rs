mod base64;
mod decompile;
mod rebuild;
mod deobfuscate;
mod game;
mod methods;
mod obfuscate;
mod payload;

use clap::{Parser, Subcommand};
use std::path::PathBuf;

#[derive(Parser)]
#[command(name = "obfuskills", version, about = "Obfuscation universe: /protect and /OpenSource")]
struct Cli {
    #[command(subcommand)]
    cmd: Commands,
}

#[derive(Subcommand)]
enum Commands {
    /// Obfuscate a project (equivalent to /protect)
    Protect {
        path: PathBuf,
        #[arg(long)]
        out: Option<PathBuf>,
        #[arg(long)]
        no_payload: bool,
    },
    /// Deobfuscate a project (equivalent to /OpenSource)
    Opensource {
        path: PathBuf,
        #[arg(long)]
        out: Option<PathBuf>,
    },
    /// Detect game engine and extract assets
    Game {
        path: PathBuf,
        #[arg(long)]
        out: Option<PathBuf>,
    },
    /// Decompile/extract everything from any file or folder (.exe, .py, .css, assets, sounds)
    Decompile {
        path: PathBuf,
        #[arg(long)]
        out: Option<PathBuf>,
    },
    /// Rebuild a project/folder into runnable artifacts
    Rebuild {
        path: PathBuf,
        #[arg(long)]
        out: Option<PathBuf>,
    },
    /// Inspect a file (type, metadata, strings count)
    Inspect {
        path: PathBuf,
    },
    /// Show method DB stats
    Stats {
        #[arg(long, default_value = "methods.db")]
        db: String,
    },
    /// Generate millions of obfuscation methods into a SQLite DB
    Gen {
        #[arg(long, default_value = "methods.db")]
        db: String,
        #[arg(long, default_value_t = 2000000)]
        count: usize,
    },
}

fn main() {
    let cli = Cli::parse();
    match cli.cmd {
        Commands::Protect { path, out, no_payload } => {
            let out = out.unwrap_or_else(|| {
                let mut p = path.clone();
                let name = p.file_name().unwrap_or_default().to_string_lossy();
                p.set_file_name(format!("{}_protected", name));
                p
            });
            match obfuscate::process_path(&path, &out, !no_payload) {
                Ok(r) => {
                    println!("Protected: {} files, {} errors", r.files, r.errors.len());
                    for e in &r.errors { println!("  err: {}", e); }
                }
                Err(e) => eprintln!("error: {}", e),
            }
        }
        Commands::Opensource { path, out } => {
            let out = out.unwrap_or_else(|| {
                let mut p = path.clone();
                let name = p.file_name().unwrap_or_default().to_string_lossy();
                p.set_file_name(format!("{}_deobf", name));
                p
            });
            match deobfuscate::process_path(&path, &out) {
                Ok(r) => {
                    println!("Deobfuscated: {} files", r.file_count);
                    println!("Methods worked: {:?}", r.methods_worked);
                }
                Err(e) => eprintln!("error: {}", e),
            }
        }
        Commands::Game { path, out } => {
            let out = out.unwrap_or_else(|| PathBuf::from("game_extracted"));
            match game::extract_assets(&path, &out) {
                Ok(r) => println!("{}", r),
                Err(e) => eprintln!("error: {}", e),
            }
        }
        Commands::Decompile { path, out } => {
            let out = out.unwrap_or_else(|| {
                let mut p = path.clone();
                let name = p.file_name().unwrap_or_default().to_string_lossy();
                p.set_file_name(format!("{}_decompiled", name));
                p
            });
            match decompile::process_path(&path, &out) {
                Ok(r) => {
                    println!("Decompiled: {} files, {} extracted", r.files, r.extracted);
                    for e in &r.errors { println!("  err: {}", e); }
                }
                Err(e) => eprintln!("error: {}", e),
            }
        }
        Commands::Rebuild { path, out } => {
            let out = out.unwrap_or_else(|| PathBuf::from("rebuilt"));
            match rebuild::process_path(&path, &out) {
                Ok(r) => println!("{}", r),
                Err(e) => eprintln!("error: {}", e),
            }
        }
        Commands::Inspect { path } => {
            if let Ok(data) = std::fs::read(&path) {
                println!("File: {}", path.display());
                println!("Size: {} bytes", data.len());
                println!("Detected: {}", decompile::detect_kind_pub(&data, path.extension().and_then(|e|e.to_str()).unwrap_or("")));
                let strs = decompile::extract_strings_pub(&data);
                println!("Strings: {}", strs.len());
            } else {
                eprintln!("cannot read file");
            }
        }
        Commands::Stats { db } => {
            let (total, bylang) = methods::stats(&db);
            println!("Methods indexed: {}", total);
            for (l, c) in bylang.iter().take(10) {
                println!("  {}: {}", l, c);
            }
        }
        Commands::Gen { db, count } => {
            match methods::gen_methods(&db, count) {
                Ok(n) => println!("Generated {} methods into {}", n, db),
                Err(e) => eprintln!("error: {}", e),
            }
        }
    }
}
