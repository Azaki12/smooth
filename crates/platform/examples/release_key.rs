//! The key releases are signed with. It is kept encrypted for this user of this computer, outside the repository.
//!
//! release_key new                  make one, unless there is one, and print the public half for `core/release.rs`
//! release_key public               print that again
//! release_key sign <exe> <version> print the signature for the notes of a release
//! release_key backup <file>        write it to a file, for a safe place; whoever has that file can sign
//! release_key restore <file>       take it from there
use smooth_core::release::{signed_text, unhex, Version, KEY};
use smooth_platform::{sign, util, vault};
use std::io::{Error, Result};

const LABEL: &str = "key pair";

fn hex(b: &[u8]) -> String {
    b.iter().map(|b| format!("{b:02x}")).collect()
}
fn wrong<T>(m: &str) -> Result<T> {
    Err(Error::other(m.to_string()))
}
fn run(args: &[&str]) -> Result<()> {
    let v = vault::separate("release key");
    let kept = || -> Result<sign::Private> { v.read(LABEL)?.and_then(|b| b.try_into().ok()).ok_or(Error::other("there is no key on this computer; `new` or `restore` first")) };
    match args {
        ["new"] => {
            if v.read(LABEL)?.is_some() {
                return wrong("there is one already. Another one would lock out every copy that knows this one");
            }
            let k = sign::new_key()?;
            v.write(LABEL, &k)?;
            println!("{}", hex(&sign::public(&kept()?)));
        }
        ["public"] => println!("{}", hex(&sign::public(&kept()?))),
        ["sign", exe, version] => {
            let k = kept()?;
            if hex(&sign::public(&k)) != KEY {
                return wrong("this is not the key Smooth knows (KEY in core/release.rs)");
            }
            let Some(version) = Version::parse(version) else { return wrong("which version?") };
            let text = signed_text(version, &util::sha256(&std::fs::read(exe)?));
            let s = sign::sign(&k, &text)?;
            if !unhex(KEY).is_some_and(|k| sign::verify(&k, &text, &s)) {
                return wrong("the signature does not fit");
            }
            println!("{}", hex(&s));
        }
        ["backup", file] => {
            if std::path::Path::new(file).exists() {
                return wrong("that file is there already");
            }
            std::fs::write(file, hex(&kept()?))?;
            println!("Written. Whoever has this file can sign releases: put it in a safe place and delete it here.");
        }
        ["restore", file] => {
            let text = std::fs::read_to_string(file)?;
            let Some(k) = unhex::<96>(text.trim()) else { return wrong("that is no key") };
            if hex(&sign::public(&k)) != KEY {
                return wrong("this is not the key Smooth knows (KEY in core/release.rs)");
            }
            // Also shows that the two halves belong together.
            if !sign::sign(&k, "x").is_ok_and(|s| sign::verify(&sign::public(&k), "x", &s)) {
                return wrong("that is no key");
            }
            v.write(LABEL, &k)?;
            println!("Taken.");
        }
        _ => return wrong("new | public | sign <exe> <version> | backup <file> | restore <file>"),
    }
    Ok(())
}
fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if let Err(e) = run(&args.iter().map(String::as_str).collect::<Vec<_>>()) {
        eprintln!("{e}");
        std::process::exit(1);
    }
}
