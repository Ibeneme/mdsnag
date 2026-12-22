use std::fs;
use std::path::PathBuf;
use std::process::Command;
use std::sync::atomic::{AtomicU32, Ordering};

struct Folder(PathBuf);

impl Folder {
    fn new(files: &[(&str, &str)]) -> Folder {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let number = NEXT.fetch_add(1, Ordering::Relaxed);
        let root = std::env::temp_dir().join(format!("mdsnag-{}-{number}", std::process::id()));
        fs::create_dir_all(&root).unwrap();
        for (name, text) in files {
            let path = root.join(name);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, text).unwrap();
        }
        Folder(root)
    }

    fn run(&self, args: &[&str]) -> (i32, String) {
        let output =
            Command::new(env!("CARGO_BIN_EXE_mdsnag")).current_dir(&self.0).args(args).output().unwrap();
        (output.status.code().unwrap(), String::from_utf8(output.stdout).unwrap())
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn good_links_pass() {
    let folder = Folder::new(&[
        ("README.md", "# Hi\n[a](docs/guide.md#set-up) [b](#hi) [c](/LICENSE) [d](docs) [e](https://x.y) [f](docs/my%20pic.png)"),
        ("docs/guide.md", "## Set up\n[up](../README.md) [out](../../elsewhere) [line](../LICENSE#L3)"),
        ("docs/my pic.png", ""),
        ("LICENSE", ""),
    ]);
    let (code, text) = folder.run(&[]);
    assert_eq!((code, text.as_str()), (0, "8 local links checked in 2 Markdown files, 0 broken.\n"));
}

#[test]
fn broken_links_are_listed_with_their_place() {
    let folder = Folder::new(&[
        ("README.md", "# Hi\n\n[a](gone.md)\n[b](#nope)\n[c](docs/Guide.md)\n[d](docs/guide.md#nope)"),
        ("docs/guide.md", ""),
        ("node_modules/x/README.md", "[a](gone.md)"),
    ]);
    let (code, text) = folder.run(&[]);
    assert_eq!(code, 1);
    for line in [
        "README.md:3  gone.md  not found",
        "README.md:4  #nope  no such heading",
        "README.md:5  docs/Guide.md  wrong letter case, the name is guide.md",
        "README.md:6  docs/guide.md#nope  no such heading",
        "4 local links checked in 2 Markdown files, 4 broken.",
    ] {
        assert!(text.contains(line), "{text}");
    }
}

#[test]
fn bad_input_is_an_error() {
    let folder = Folder::new(&[]);
    assert_eq!(folder.run(&["--nope"]).0, 2);
    assert_eq!(folder.run(&["missing"]).0, 2);
}
