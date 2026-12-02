mod base64;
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
