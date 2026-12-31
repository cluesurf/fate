//! Standalone CLI binary (`fate-verify-min`) for Checker B.
//! Reads canonical `BEAM` v1 (`deck.proof.beam`) bytes from a file, `--stdin`,
//! `--stdin-hex`, or `--batch-cases` (newline-delimited cases), verifies them
//! with zero Fate compiler codegen, and emits deterministic trust manifests.

use fate_verify_min::{from_hex, sha256, to_hex, verify_proof_beam, VerifyPolicy};
use std::env;
use std::fs;
use std::io::{self, BufRead, Read, Write};
use std::process;

fn run_batch_line(base_policy: &VerifyPolicy, trimmed: &str) -> String {
    let mut case_policy = base_policy.clone();
    let parts: Vec<&str> = trimmed.split('|').collect();
    let hex_payload = if parts.len() == 5 || parts.len() == 6 {
        if let Ok(limit) = parts[0].trim().parse::<usize>() {
            case_policy.step_limit = limit;
        }
        case_policy.enforce_pure_constructive = parts[1].trim() != "0";
        case_policy.allowed_axioms.clear();
        for ax in parts[2].split(',') {
            let clean = ax.trim();
            if !clean.is_empty() {
                case_policy.allowed_axioms.insert(clean.to_string());
            }
        }
        let lock_str = parts[3].trim().to_lowercase();
        if !lock_str.is_empty() {
            case_policy.expected_lock_digest = lock_str;
        }
        if parts.len() == 6 {
            case_policy.expected_import_seals.clear();
            for entry in parts[4].split(',') {
                let clean = entry.trim();
                if let Some((mod_path, digest)) = clean.split_once('=') {
                    let norm = digest.trim().to_lowercase();
                    if !mod_path.is_empty() {
                        case_policy.expected_import_seals.insert(mod_path.to_string(), norm);
                    }
                }
            }
            parts[5].trim()
        } else {
            parts[4].trim()
        }
    } else {
        trimmed
    };
    match from_hex(hex_payload) {
        Ok(bytes) => verify_proof_beam(&bytes, &case_policy).to_json(),
        Err(code) => format!("{{\"ok\":false,\"axioms\":[],\"open_claims\":[],\"oracles\":[],\"import_seals\":[],\"verified_count\":0,\"error_code\":\"{code}\",\"error_message\":\"Invalid hex input\"}}"),
    }
}

fn main() {
    let args: Vec<String> = env::args().skip(1).collect();
    let mut policy = VerifyPolicy::default();
    let mut format = String::from("json");
    let mut use_stdin = false;
    let mut use_stdin_hex = false;
    let mut use_batch_cases = false;
    let mut batch_file_path: Option<String> = None;
    let mut input_path: Option<String> = None;

    let mut i = 0usize;
    while i < args.len() {
        match args[i].as_str() {
            "--stdin" => use_stdin = true,
            "--stdin-hex" => use_stdin_hex = true,
            "--batch-cases" => use_batch_cases = true,
            "--batch-file" => {
                i += 1;
                match args.get(i) {
                    Some(p) => batch_file_path = Some(p.clone()),
                    None => {
                        eprintln!("missing value for --batch-file");
                        process::exit(2);
                    }
                }
            }
            "--allow-all-axioms" => policy.enforce_pure_constructive = false,
            "--expected-lock-hash" => {
                i += 1;
                if let Some(v) = args.get(i) {
                    let normalized = v.trim().to_lowercase();
                    if normalized.len() != 64 || from_hex(&normalized).is_err() {
                        eprintln!("invalid value for --expected-lock-hash (expected 64-character hex SHA-256)");
                        process::exit(2);
                    }
                    policy.expected_lock_digest = normalized;
                } else {
                    eprintln!("missing value for --expected-lock-hash");
                    process::exit(2);
                }
            }
            "--lock-file" => {
                i += 1;
                let path = match args.get(i) {
                    Some(p) => p,
                    None => {
                        eprintln!("missing value for --lock-file");
                        process::exit(2);
                    }
                };
                match fs::read(path) {
                    Ok(bytes) => policy.expected_lock_digest = to_hex(&sha256(&bytes)),
                    Err(error) => {
                        eprintln!("failed to read lock file: {error}");
                        process::exit(2);
                    }
                }
            }
            "--expected-import-seal" => {
                i += 1;
                let entry = match args.get(i) {
                    Some(v) => v,
                    None => {
                        eprintln!("missing value for --expected-import-seal");
                        process::exit(2);
                    }
                };
                match entry.split_once('=') {
                    Some((module_path, digest)) => {
                        let normalized = digest.trim().to_lowercase();
                        if module_path.is_empty() || normalized.len() != 64 || from_hex(&normalized).is_err() {
                            eprintln!("invalid value for --expected-import-seal (expected <module>=<64-hex>)");
                            process::exit(2);
                        }
                        if let Some(previous) = policy.expected_import_seals.insert(module_path.to_string(), normalized.clone()) {
                            if previous != normalized {
                                eprintln!("conflicting duplicate --expected-import-seal for module {module_path}");
                                process::exit(2);
                            }
                        }
                    }
                    _ => {
                        eprintln!("invalid value for --expected-import-seal (expected <module>=<64-hex>)");
                        process::exit(2);
                    }
                }
            }
            "--allow-axiom" => {
                i += 1;
                if let Some(v) = args.get(i) {
                    policy.allowed_axioms.insert(v.clone());
                } else {
                    eprintln!("missing value for --allow-axiom");
                    process::exit(2);
                }
            }
            "--step-limit" => {
                i += 1;
                let parsed = args.get(i).and_then(|v| v.parse::<usize>().ok());
                match parsed {
                    Some(limit) => policy.step_limit = limit,
                    None => {
                        eprintln!("invalid value for --step-limit");
                        process::exit(2);
                    }
                }
            }
            "--format" => {
                i += 1;
                if let Some(v) = args.get(i) {
                    format = v.clone();
                }
            }
            other if !other.starts_with("--") && input_path.is_none() => {
                input_path = Some(other.to_string());
            }
            other => {
                eprintln!("unknown argument: {other}");
                process::exit(2);
            }
        }
        i += 1;
    }

    if let Some(batch_path) = batch_file_path {
        let content = match fs::read_to_string(&batch_path) {
            Ok(s) => s,
            Err(error) => {
                eprintln!("failed to read batch file {batch_path}: {error}");
                process::exit(2);
            }
        };
        let stdout = io::stdout();
        let mut handle = io::BufWriter::new(stdout.lock());
        for line in content.lines() {
            let trimmed = line.trim();
            if trimmed.is_empty() {
                continue;
            }
            let json = run_batch_line(&policy, trimmed);
            if let Err(error) = writeln!(handle, "{json}") {
                eprintln!("failed to write batch output: {error}");
                process::exit(2);
            }
        }
        let _ = handle.flush();
        process::exit(0);
    }

    if use_batch_cases {
        let stdin = io::stdin();
        let stdout = io::stdout();
        let mut handle = io::BufWriter::new(stdout.lock());
        for line_res in stdin.lock().lines() {
            let line = match line_res {
                Ok(l) => l,
                Err(error) => {
                    eprintln!("failed to read batch line: {error}");
                    process::exit(2);
                }
            };
            let trimmed = line.trim();
            if trimmed.is_empty() {
                continue;
            }
            let json = run_batch_line(&policy, trimmed);
            if let Err(error) = writeln!(handle, "{json}") {
                eprintln!("failed to write batch output: {error}");
                process::exit(2);
            }
        }
        let _ = handle.flush();
        process::exit(0);
    }

    let raw_bytes: Vec<u8> = if use_stdin_hex {
        let mut hex = String::new();
        if let Err(error) = io::stdin().read_to_string(&mut hex) {
            eprintln!("failed to read stdin: {error}");
            process::exit(2);
        }
        match from_hex(&hex) {
            Ok(bytes) => bytes,
            Err(code) => {
                println!("{{\"ok\":false,\"axioms\":[],\"open_claims\":[],\"oracles\":[],\"import_seals\":[],\"verified_count\":0,\"error_code\":\"{code}\",\"error_message\":\"Invalid hex input\"}}");
                process::exit(1);
            }
        }
    } else if use_stdin {
        let mut buf = Vec::new();
        if let Err(error) = io::stdin().read_to_end(&mut buf) {
            eprintln!("failed to read stdin: {error}");
            process::exit(2);
        }
        buf
    } else if let Some(path) = input_path {
        match fs::read(&path) {
            Ok(bytes) => bytes,
            Err(error) => {
                eprintln!("failed to read input file {path}: {error}");
                process::exit(2);
            }
        }
    } else {
        eprintln!("usage: fate-verify-min [--stdin | --stdin-hex | --batch-cases | <file>] [--expected-lock-hash <hex>] [--lock-file <path>] [--expected-import-seal <module=hex>] [--allow-axiom <name>] [--allow-all-axioms] [--step-limit <n>] [--format json|text]");
        process::exit(2);
    };

    let manifest = verify_proof_beam(&raw_bytes, &policy);
    if format == "text" {
        print!("{}", manifest.to_text());
    } else {
        println!("{}", manifest.to_json());
    }
    process::exit(if manifest.ok { 0 } else { 1 });
}
