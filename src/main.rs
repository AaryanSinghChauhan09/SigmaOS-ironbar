//! ironbar — SigmaOS bar configuration tool.
//!
//! Usage:
//!   ironbar list|show|modules|widget-config|set [file]
//!   ironbar default-paths
//!
//! Commands:
//!   list            Show config summary (position, modules count)
//!   show            Dump the full config as JSON
//!   modules         List module names in layout order
//!   widget-config N Show merged config for widget N
//!   set K V         Set a top-level key (position/height/visible/...) and
//!                   write the file back — V parsed as JSON when possible
//!   default-paths   Show config search paths

use sigmaos_ironbar::ironbar::{self, IronbarConfig};
use std::io::Write;
use std::path::PathBuf;
use std::process::ExitCode;

fn resolve_path(args: &[String], idx: usize) -> PathBuf {
    if let Some(p) = args.get(idx) {
        return PathBuf::from(p);
    }
    IronbarConfig::default_paths()
        .into_iter()
        .find(|p| p.exists())
        .unwrap_or_else(|| {
            std::env::var("HOME")
                .map(|h| PathBuf::from(h).join(".config/ironbar/config.json"))
                .unwrap_or_else(|_| PathBuf::from("config.json"))
        })
}

fn emit(s: &str) -> ExitCode {
    let mut out = std::io::stdout().lock();
    match out.write_all(s.as_bytes()).and_then(|_| out.flush()) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) if e.kind() == std::io::ErrorKind::BrokenPipe => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("ironbar: write failed: {e}");
            ExitCode::FAILURE
        }
    }
}

fn usage() -> ! {
    eprintln!("usage: ironbar list|show|modules|widget-config|set|default-paths [args]");
    std::process::exit(2);
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let Some(cmd) = args.first() else { usage() };

    match cmd.as_str() {
        "default-paths" => {
            let mut s = String::new();
            for p in IronbarConfig::default_paths() {
                s.push_str(&format!("{}\n", p.display()));
            }
            emit(&s)
        }
        "list" | "show" | "modules" | "widget-config" => {
            let name_idx = if cmd.as_str() == "widget-config" {
                2
            } else {
                1
            };
            let path = resolve_path(&args, name_idx);
            let cfg = match IronbarConfig::load(&path) {
                Ok(c) => c,
                Err(e) => {
                    eprintln!("ironbar: {e}");
                    return ExitCode::FAILURE;
                }
            };
            match cmd.as_str() {
                "list" => emit(&format!(
                    "position={} height={} visible={} modules={} ({}/{}/{})\nfile: {}\n",
                    cfg.position,
                    cfg.height,
                    cfg.visible,
                    cfg.module_count(),
                    cfg.modules_left.len(),
                    cfg.modules_center.len(),
                    cfg.modules_right.len(),
                    path.display()
                )),
                "show" => match cfg.to_json() {
                    Ok(j) => emit(&format!("{j}\n")),
                    Err(e) => {
                        eprintln!("ironbar: {e}");
                        ExitCode::FAILURE
                    }
                },
                "modules" => {
                    let mut s = String::new();
                    for m in cfg.modules() {
                        s.push_str(&format!("{}\n", m.name));
                    }
                    emit(&s)
                }
                _ => {
                    // widget-config <name>
                    let Some(name) = args.get(1) else { usage() };
                    match serde_json::to_string_pretty(&cfg.widget_config(name)) {
                        Ok(j) => emit(&format!("{j}\n")),
                        Err(e) => {
                            eprintln!("ironbar: {e}");
                            ExitCode::FAILURE
                        }
                    }
                }
            }
        }
        "set" => {
            let (Some(key), Some(val)) = (args.get(1), args.get(2)) else {
                usage()
            };
            let path = resolve_path(&args, 3);
            let mut cfg = match IronbarConfig::load(&path) {
                Ok(c) => c,
                Err(e) => {
                    eprintln!("ironbar: {e}");
                    return ExitCode::FAILURE;
                }
            };
            // parse value as JSON when possible (numbers, bools, arrays,
            // objects, quoted strings), else keep as string
            let value: serde_json::Value = serde_json::from_str(val)
                .unwrap_or_else(|_| serde_json::Value::String(val.clone()));
            match key.as_str() {
                "position" => match value
                    .as_str()
                    .and_then(|s| ironbar::Position::parse(s).ok())
                {
                    Some(p) => cfg.position = p,
                    None => {
                        eprintln!("ironbar: bad position '{val}'");
                        return ExitCode::FAILURE;
                    }
                },
                "height" => match value.as_u64() {
                    Some(h) => cfg.height = h as u32,
                    None => {
                        eprintln!("ironbar: height must be a number");
                        return ExitCode::FAILURE;
                    }
                },
                "visible" | "hide_empty" => match value.as_bool() {
                    Some(b) => {
                        if key == "visible" {
                            cfg.visible = b;
                        } else {
                            cfg.hide_empty = b;
                        }
                    }
                    None => {
                        eprintln!("ironbar: {key} must be true/false");
                        return ExitCode::FAILURE;
                    }
                },
                "output" => {
                    cfg.output = value.as_str().unwrap_or(val).to_string();
                }
                other => {
                    cfg.extra.insert(other.to_string(), value);
                }
            }
            match cfg
                .to_json()
                .and_then(|j| std::fs::write(&path, j).map_err(ironbar::IronbarError::from))
            {
                Ok(()) => {
                    println!("{key} = {val}");
                    ExitCode::SUCCESS
                }
                Err(e) => {
                    eprintln!("ironbar: {e}");
                    ExitCode::FAILURE
                }
            }
        }
        _ => usage(),
    }
}
