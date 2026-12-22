mod markdown;

use std::collections::{HashMap, HashSet};
use std::fmt::Write as _;
use std::fs;
use std::io::{self, Write as _};
use std::path::{Component, Path, PathBuf};
use std::process::ExitCode;

use markdown::Page;

const HELP: &str = "\
mdsnag: finds broken local links, images and heading anchors in Markdown.
Web links are not opened, so it is quick and works offline.

USAGE:
    mdsnag [OPTIONS] [FOLDER]

OPTIONS:
    -h, --help     Show this help
    -V, --version  Show the version

EXIT CODES:
    0  no broken links    1  broken links found    2  something went wrong
";

const SKIPPED: &[&str] = &["node_modules", "target", "vendor", "dist", "build", "venv"];

fn main() -> ExitCode {
    match run() {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::from(1),
        Err(error) => {
            eprintln!("mdsnag: {error}");
            ExitCode::from(2)
        }
    }
}

fn run() -> Result<bool, String> {
    let mut folder = None;
    for arg in std::env::args_os().skip(1) {
        match &*arg.to_string_lossy() {
            "-h" | "--help" => return print(HELP).map(|()| true),
            "-V" | "--version" => {
                return print(concat!("mdsnag ", env!("CARGO_PKG_VERSION"), "\n")).map(|()| true)
            }
            other if other.starts_with('-') => return Err(format!("unknown option '{other}'")),
            _ if folder.is_none() => folder = Some(PathBuf::from(arg)),
            _ => return Err("give only one folder".into()),
        }
    }
    let root = folder.unwrap_or_else(|| PathBuf::from("."));
    if !root.is_dir() {
        return Err(format!("{} is not a folder", root.display()));
    }

    let mut files = Vec::new();
    collect(&root, Path::new(""), &mut files);
    files.sort();
    let mut checker = Checker { root: &root, pages: HashMap::new(), listings: HashMap::new() };
    let mut out = String::new();
    let (mut links, mut broken) = (0, 0);
    for file in &files {
        let found: Vec<(String, usize)> = checker.page(file)?.links.clone();
        for (target, line) in found {
            if markdown::is_external(&target) {
                continue;
            }
            links += 1;
            if let Some(problem) = checker.problem(file, &target)? {
                broken += 1;
                let _ = writeln!(out, "{}:{line}  {target}  {problem}", file.display());
            }
        }
    }
    if broken > 0 {
        out.push('\n');
    }
    let _ = writeln!(
        out,
        "{} checked in {}, {broken} broken.",
        count(links, "local link"),
        count(files.len(), "Markdown file")
    );
    print(&out)?;
    Ok(broken == 0)
}

fn count(number: usize, noun: &str) -> String {
    format!("{number} {noun}{}", if number == 1 { "" } else { "s" })
}

fn collect(root: &Path, folder: &Path, files: &mut Vec<PathBuf>) {
    let Ok(entries) = fs::read_dir(root.join(folder)) else { return };
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        // `file_type` does not follow links, so loops are impossible.
        let Ok(kind) = entry.file_type() else { continue };
        let path = folder.join(entry.file_name());
        if kind.is_dir() {
            if (!name.starts_with('.') || name == ".github") && !SKIPPED.contains(&name.as_str()) {
                collect(root, &path, files);
            }
        } else if kind.is_file() && is_markdown(&path) {
            files.push(path);
        }
    }
}

fn is_markdown(path: &Path) -> bool {
    path.extension().is_some_and(|extension| {
        extension.eq_ignore_ascii_case("md") || extension.eq_ignore_ascii_case("markdown")
    })
}

struct Checker<'a> {
    root: &'a Path,
    pages: HashMap<PathBuf, Page>,
    listings: HashMap<PathBuf, HashSet<String>>,
}

impl Checker<'_> {
    fn page(&mut self, file: &Path) -> Result<&Page, String> {
        if !self.pages.contains_key(file) {
            let bytes = fs::read(self.root.join(file))
                .map_err(|error| format!("could not read {}: {error}", file.display()))?;
            self.pages.insert(file.to_path_buf(), markdown::parse(&String::from_utf8_lossy(&bytes)));
        }
        Ok(&self.pages[file])
    }

    fn problem(&mut self, file: &Path, target: &str) -> Result<Option<String>, String> {
        let (path, anchor) = target.split_once('#').unwrap_or((target, ""));
        let path = markdown::decode(path.split('?').next().unwrap_or(path));
        let destination = if path.is_empty() {
            file.to_path_buf()
        } else {
            // On GitHub a leading slash means the top of the repository.
            let joined = match path.strip_prefix('/') {
                Some(path) => PathBuf::from(path),
                None => file.parent().unwrap_or(Path::new("")).join(&path),
            };
            let Some(tidy) = tidy(&joined) else {
                // Points outside the folder being checked, so there is nothing to compare.
                return Ok(None);
            };
            if let Some(problem) = self.missing(&tidy) {
                return Ok(Some(problem));
            }
            tidy
        };
        if anchor.is_empty() || !is_markdown(&destination) || !self.root.join(&destination).is_file() {
            return Ok(None);
        }
        let anchor = markdown::decode(anchor);
        let found = self.page(&destination)?.anchors.contains(&anchor.to_lowercase());
        // GitHub adds `#top`, and `#L10` points to a line.
        let built_in = anchor == "top"
            || anchor.strip_prefix('L').is_some_and(|rest| rest.starts_with(|c: char| c.is_ascii_digit()));
        Ok((!found && !built_in).then(|| "no such heading".to_string()))
    }

    /// Walks the path one folder at a time, so wrong letter case is caught on any computer.
    fn missing(&mut self, path: &Path) -> Option<String> {
        let mut folder = PathBuf::new();
        for part in path.components() {
            let name = part.as_os_str().to_string_lossy().into_owned();
            let root = self.root;
            let names = self.listings.entry(folder.clone()).or_insert_with(|| {
                fs::read_dir(root.join(&folder))
                    .into_iter()
                    .flatten()
                    .flatten()
                    .map(|entry| entry.file_name().to_string_lossy().into_owned())
                    .collect()
            });
            if !names.contains(&name) {
                let similar = names.iter().find(|other| other.to_lowercase() == name.to_lowercase());
                return Some(match similar {
                    Some(real) => format!("wrong letter case, the name is {real}"),
                    None => "not found".to_string(),
                });
            }
            folder.push(name);
        }
        None
    }
}

/// Resolves `.` and `..`. `None` when the path leaves the folder.
fn tidy(path: &Path) -> Option<PathBuf> {
    let mut parts = Vec::new();
    for part in path.components() {
        match part {
            Component::Normal(name) => parts.push(name),
            Component::ParentDir => {
                parts.pop()?;
            }
            Component::CurDir => {}
            _ => return None,
        }
    }
    Some(parts.into_iter().collect())
}

/// Like `print!`, but piping into `head` ends quietly instead of crashing.
fn print(text: &str) -> Result<(), String> {
    match io::stdout().lock().write_all(text.as_bytes()) {
        Err(error) if error.kind() != io::ErrorKind::BrokenPipe => Err(error.to_string()),
        _ => Ok(()),
    }
}
