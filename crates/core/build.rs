//! Every language has the same English texts in front of its own ones. In the program they are only once, which makes it 300 KB smaller.
use std::collections::BTreeMap;
use std::path::Path;

fn main() {
    println!("cargo:rerun-if-changed=src/lang");
    let out = std::env::var("OUT_DIR").expect("OUT_DIR");
    let mut all: Vec<(std::ffi::OsString, String, BTreeMap<String, String>)> = vec![];
    for f in std::fs::read_dir("src/lang").expect("src/lang").flatten() {
        let text = std::fs::read_to_string(f.path()).expect("a language is no text");
        let (head, rest): (Vec<_>, Vec<_>) = text.lines().partition(|l| l.starts_with('@'));
        let texts = rest.iter().filter_map(|l| l.split_once(" = ")).map(|(k, v)| (k.to_string(), v.trim().to_string())).collect();
        all.push((f.file_name(), head.join("\n"), texts));
    }
    let keys: Vec<String> = all.iter().flat_map(|l| l.2.keys()).collect::<std::collections::BTreeSet<_>>().into_iter().cloned().collect();
    let write = |name: &Path, text: String| std::fs::write(Path::new(&out).join(name), text).expect("OUT_DIR cannot be written to");
    write(Path::new("keys"), keys.join("\n"));
    for (name, head, texts) in &all {
        // One line for each key. What is missing is empty, and a test says so.
        let own: Vec<&str> = if texts.is_empty() { vec![] } else { keys.iter().map(|k| texts.get(k).map_or("", String::as_str)).collect() };
        write(Path::new(name), format!("{head}\n{}", own.join("\n")));
    }
}
