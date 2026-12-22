//! The only door to the folder: `.part` files of it and below, never through a link.

use std::fs::{self, File};
use std::io::Read;
use std::path::{Component, Path, PathBuf};

pub const MAX_TEXT: usize = 256 * 1024;
const MAX_LISTED: usize = 1000;

/// The file that `name` designates, which may not exist yet; its folder does.
pub fn resolve(root: &Path, name: &str) -> Result<PathBuf, String> {
    let refused = |why: &str| Err(format!("`{name}` is refused: {why}"));
    if !name.ends_with(".part") {
        return refused("only `.part` files");
    }
    if name.contains(['\\', '\0']) || Path::new(name).components().any(|c| !matches!(c, Component::Normal(_))) {
        return refused("give a path inside the folder, such as `box.part` or `sub/box.part`");
    }
    let mut path = root.to_path_buf();
    let mut steps = name.split('/').peekable();
    while let Some(step) = steps.next() {
        path.push(step);
        let last = steps.peek().is_none();
        match fs::symlink_metadata(&path) {
            Ok(found) if found.is_symlink() => return refused("it goes through a symbolic link"),
            Ok(found) if last && !found.is_file() => return refused("it is not a file"),
            Ok(found) if !last && !found.is_dir() => return refused("its folder does not exist"),
            Ok(_) => {}
            Err(e) if last && e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return refused("its folder does not exist"),
            Err(e) => return refused(&e.to_string()),
        }
    }
    Ok(path)
}

pub fn read(path: &Path, name: &str) -> Result<String, String> {
    let fail = |e: std::io::Error| format!("cannot read `{name}`: {e}");
    let mut text = String::new();
    File::open(path).map_err(fail)?.take(MAX_TEXT as u64 + 1).read_to_string(&mut text).map_err(fail)?;
    if text.len() > MAX_TEXT {
        return Err(format!("`{name}` is larger than {} KiB", MAX_TEXT / 1024));
    }
    Ok(text)
}

/// What `write_part` asks back, to know that the file is still the text that was read (FNV-1a).
pub fn revision(text: &str) -> String {
    let hash = text.bytes().fold(0xcbf2_9ce4_8422_2325_u64, |h, b| (h ^ u64::from(b)).wrapping_mul(0x100_0000_01b3));
    format!("{hash:016x}")
}

/// The parts, as paths from the folder; hidden files and links are left out.
pub fn list(root: &Path) -> Vec<String> {
    let (mut parts, mut folders) = (Vec::new(), vec![PathBuf::new()]);
    while let Some(folder) = folders.pop() {
        let Ok(entries) = fs::read_dir(root.join(&folder)) else { continue };
        for entry in entries.flatten() {
            let Ok(name) = entry.file_name().into_string() else { continue };
            let Ok(kind) = entry.file_type() else { continue };
            if name.starts_with('.') {
                continue;
            }
            let path = folder.join(&name);
            if kind.is_dir() {
                folders.push(path);
            } else if kind.is_file() && name.ends_with(".part") && parts.len() < MAX_LISTED {
                parts.extend(path.to_str().map(String::from));
            }
        }
    }
    parts.sort();
    parts
}
