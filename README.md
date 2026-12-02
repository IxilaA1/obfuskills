# obfuskills

Ultra-fast Rust tool for **obfuscating** and **deobfuscating** codebases — `/protect` and `/OpenSource` for any project or game, at any size.

- **Rust, release-optimized** (LTO, opt-level 3): processes whole projects in seconds.
- **Millions of methods** stored in a **SQLite** DB (`methods.db`) read instantly — no slow JSON.
- **Payload packing** with zlib + base64; name mangling + string encoding; `.map.json` for lossless name recovery.
- **Game engine detection** (Unity / Unreal / Godot / GameMaker) with extraction reports.
- Round-trip verified on Python and JavaScript (protected output runs, deobfuscated output is byte-identical to the original).

## Commands

```
obfuskills protect <path> [--out DIR] [--no-payload]
obfuskills opensource <path> [--out DIR]
obfuskills decompile <path> [--out DIR]   # universal: .exe/.py/.css/anything -> code + assets + sounds
nobfuskills rebuild <path> [--out DIR]    # regenerate runnable artifacts from an extracted folder
nobfuskills inspect <path>                # file type, metadata, strings count
nobfuskills game <path> [--out DIR]
obfuskills stats [--db methods.db]
obfuskills gen [--db methods.db] [--count N]   # default 2,000,000
```

## Build

```bash
cargo build --release
# binary: target/release/obfuskills (or .exe on Windows)
```

## Quick start

```bash
# 1. Generate the method index (once)
./target/release/obfuskills gen --count 2000000

# 2. Protect a project
./target/release/obfuskills protect ./myapp --out ./myapp_protected

# 3. Recover the source
./target/release/obfuskills opensource ./myapp_protected --out ./myapp_recovered
```

The protected Python/JS runs unchanged; `opensource` restores identifiers via the saved `.map.json` files and decodes packed payloads and strings.

## Notes

- `methods.db` is generated (up to hundreds of MB) and is gitignored. Regenerate with `gen`.
- `target/` is gitignored.
- Game asset extraction depends on engine-specific external tools (AssetRipper, FModel, gdsdecomp, ...); this tool detects the engine and writes an extraction report.

## License

MIT
"