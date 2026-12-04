//! `marshal-feed-check [--public-key <file>] <latest.json> <version> <SHA256SUMS>
//! <platform>=<file>... [--recorded <file>=<sha256>]...`: the release run's check of the feed
//! it wrote, before anything is published. its embedded `release-public-key.txt` is
//! independent of the app's key so an old-key-signed transition can carry a new app key. it
//! exits 1 listing every problem. `--public-key` is only for throwaway merge checks, never a
//! release run, and stays first when given.
//!
//! a file is checked against the hash `SHA256SUMS` lists for its name. `--recorded` hands
//! over the hash of a file that list cannot hold, because a job after the build made it, and
//! may appear anywhere after `--public-key`. a name given to it is not looked up in
//! `SHA256SUMS`, and is refused if that file lists it too.

use std::path::Path;
use std::process::ExitCode;

use marshal_feed::{Released, check_feed, recorded_sha256};

const USAGE: &str = "usage: marshal-feed-check [--public-key <file>] <latest.json> <version> <SHA256SUMS> <platform>=<file>... [--recorded <file>=<sha256>]...";

fn main() -> ExitCode {
    match run(&std::env::args().skip(1).collect::<Vec<_>>()) {
        Ok(lines) => {
            for line in lines {
                println!("{line}");
            }
            ExitCode::SUCCESS
        }
        Err(problems) => {
            for problem in problems {
                eprintln!("error: {problem}");
            }
            ExitCode::FAILURE
        }
    }
}

fn read(path: &str) -> Result<Vec<u8>, String> {
    std::fs::read(path).map_err(|error| format!("{path}: {error}"))
}

/// a hash given with `--recorded`: the name of the file it is for, and its SHA-256.
struct Recorded<'a> {
    name: &'a str,
    sha256: &'a str,
}

/// the arguments that are not `--recorded` options, and the hashes those hand over; what
/// is wrong with an option is listed, and the option is left out.
fn split_recorded(arguments: &[String]) -> (Vec<&String>, Vec<Recorded<'_>>, Vec<String>) {
    let mut rest = Vec::new();
    let mut recorded: Vec<Recorded<'_>> = Vec::new();
    let mut problems = Vec::new();
    let mut remaining = arguments.iter();
    while let Some(argument) = remaining.next() {
        if argument != "--recorded" {
            rest.push(argument);
            continue;
        }
        let Some(entry) = remaining.next() else {
            problems.push("--recorded is not followed by <file>=<sha256>".to_string());
            continue;
        };
        match entry.split_once('=') {
            Some((name, sha256))
                if !name.is_empty()
                    && sha256.len() == 64
                    && sha256
                        .bytes()
                        .all(|byte| matches!(byte, b'0'..=b'9' | b'a'..=b'f')) =>
            {
                if recorded.iter().any(|earlier| earlier.name == name) {
                    problems.push(format!("--recorded names {name} twice"));
                } else {
                    recorded.push(Recorded { name, sha256 });
                }
            }
            _ => problems.push(format!(
                "'{entry}' is not <file>=<sha256> with 64 lower-case hexadecimal digits"
            )),
        }
    }
    (rest, recorded, problems)
}

fn run(arguments: &[String]) -> Result<Vec<String>, Vec<String>> {
    let (key_file, arguments) = match arguments {
        [flag, file, rest @ ..] if flag == "--public-key" => (Some(file), rest),
        _ => (None, arguments),
    };
    let (arguments, recorded, mut problems) = split_recorded(arguments);
    let [feed, version, sums, files @ ..] = arguments.as_slice() else {
        return Err(vec![USAGE.to_string()]);
    };
    if files.is_empty() {
        return Err(vec![USAGE.to_string()]);
    }
    let feed = String::from_utf8(read(feed).map_err(|error| vec![error])?)
        .map_err(|_| vec![format!("{feed} is not text")])?;
    let sums_path = sums;
    let sums = String::from_utf8(read(sums).map_err(|error| vec![error])?)
        .map_err(|_| vec![format!("{sums_path} is not text")])?;
    let mut loaded = Vec::new();
    let mut named = Vec::new();
    for file in files {
        let Some((platform, path)) = file.split_once('=') else {
            problems.push(format!("'{file}' is not <platform>=<file>"));
            continue;
        };
        let name = Path::new(path)
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or(path)
            .to_string();
        named.push(name.clone());
        let handed_over = recorded.iter().find(|entry| entry.name == name);
        let Some(sha256) = handed_over
            .map(|entry| entry.sha256)
            .or_else(|| recorded_sha256(&sums, &name))
        else {
            problems.push(format!("{sums_path} has no line for {name}"));
            continue;
        };
        match read(path) {
            Ok(bytes) => loaded.push((platform, name, bytes, sha256)),
            Err(error) => problems.push(error),
        }
    }
    for entry in &recorded {
        if recorded_sha256(&sums, entry.name).is_some() {
            problems.push(format!(
                "--recorded names {}, which {sums_path} lists too",
                entry.name
            ));
        }
        if !named.iter().any(|name| name == entry.name) {
            problems.push(format!(
                "--recorded names {}, which no <platform>=<file> argument names",
                entry.name
            ));
        }
    }
    if !problems.is_empty() {
        return Err(problems);
    }
    let public_key = match key_file {
        Some(file) => String::from_utf8(read(file).map_err(|error| vec![error])?)
            .map_err(|_| vec![format!("{file} is not text")])?
            .trim_end()
            .to_string(),
        None => include_str!("../release-public-key.txt")
            .trim_end()
            .to_string(),
    };
    let released: Vec<Released<'_>> = loaded
        .iter()
        .map(|(platform, name, bytes, recorded)| Released {
            platform,
            name,
            bytes,
            recorded_sha256: recorded,
        })
        .collect();
    check_feed(&feed, version, &released, &public_key)
        .map_err(|refusals| refusals.iter().map(ToString::to_string).collect::<Vec<_>>())?;
    let key = key_file.map_or_else(|| "the release-verification key".to_string(), Clone::clone);
    Ok(released
        .iter()
        .map(|file| {
            format!(
                "{}: {} is signed for {version} with {key}, at its release address",
                file.platform, file.name
            )
        })
        .collect())
}
