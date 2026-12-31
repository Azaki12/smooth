//! Short sounds: those of Windows, and files of the user.
use std::path::PathBuf;
use windows::core::*;
use windows::Win32::Media::Audio::*;

/// The sounds for alarms Windows comes with, by the names of their files.
pub fn all() -> &'static [String] {
    static ALL: std::sync::OnceLock<Vec<String>> = std::sync::OnceLock::new();
    ALL.get_or_init(|| {
        let names = ["Alarm", "Ring"].into_iter().flat_map(|k| (1..=10).map(move |n| format!("{k}{n:02}")));
        names.filter(|n| path(n).is_file()).collect()
    })
}
fn path(name: &str) -> PathBuf {
    if name.contains(['\\', '/']) {
        return name.into();
    }
    PathBuf::from(std::env::var_os("SystemRoot").unwrap_or("C:\\Windows".into())).join("Media").join(format!("{name}.wav"))
}
/// Play it once, instead of what is playing. `false`: it is not there, or no sound.
pub fn play(name: &str) -> bool {
    let p = path(name);
    p.is_file() && unsafe { PlaySoundW(&HSTRING::from(p.as_os_str()), None, SND_FILENAME | SND_ASYNC | SND_NODEFAULT) }.as_bool()
}
pub fn stop() {
    unsafe {
        let _ = PlaySoundW(None, None, SND_FLAGS(0));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_name_is_one_of_windows_and_a_path_is_a_file() {
        assert!(path("Alarm03").ends_with("Media\\Alarm03.wav"));
        assert_eq!(path("D:\\bell.wav"), PathBuf::from("D:\\bell.wav"));
        assert!(!play("D:\\there is no such folder\\bell.wav") && !play("Nothing"));
        assert!(all().iter().all(|n| path(n).is_file()));
    }
}
