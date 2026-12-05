//! Recycle bin (P6-TUF-04): deleting moves a file or folder into `<volume>/.cos/` on the same disk (a rename,
//! so nothing is copied), and `<volume>/.cos/.unde` remembers where each item came from, one `name<TAB>path`
//! line per item. Items can be put back (`restore`) or deleted for good (`remove_tree`, `empty`).
//! The volume of a path is its first folder (`/usb/a/b` -> `/usb`), because the disks are mounted there.
//! Included by the programs that have a heap (`#[path = "../cos.rs"] mod cos;`); the library itself has none.

use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;

/// The bin's folder name, at the top of each volume.
pub const BIN: &str = ".cos";
/// The file inside the bin with the original places.
pub const INDEX: &str = ".unde";
/// Folders deeper than this are not deleted (a loop guard).
const MAX_DEPTH: usize = 8;

pub fn join(dir: &str, name: &str) -> String {
    if dir.ends_with('/') { format!("{}{}", dir, name) } else { format!("{}/{}", dir, name) }
}

fn parent(p: &str) -> &str {
    match p.rfind('/') {
        Some(0) | None => "/",
        Some(i) => &p[..i],
    }
}

fn file_name(p: &str) -> &str {
    p.rsplit('/').next().unwrap_or("")
}

/// `/usb/a/b` -> `/usb`; `/` and `/x` -> themselves (`/x` is a volume of its own).
pub fn volume(path: &str) -> &str {
    let rest = path.strip_prefix('/').unwrap_or(path);
    match rest.find('/') {
        Some(i) => &path[..i + 1],
        None => path,
    }
}

/// The bin of the volume that holds `path`.
pub fn bin_of(path: &str) -> String {
    join(volume(path), BIN)
}

/// True for the bin folder itself and everything inside it.
pub fn in_bin(path: &str) -> bool {
    path.split('/').any(|p| p == BIN)
}

/// True for names the file manager does not show (the bin and its index).
pub fn hidden(name: &str) -> bool {
    name == BIN || name == INDEX
}

/// The names in `dir`: (name, is a folder), or a negative error.
pub fn list_dir(dir: &str) -> Result<Vec<(String, bool)>, i64> {
    let mut buf = alloc::vec![0u8; 16 * 1024];
    let n = cyber_user::list(dir, &mut buf);
    if n < 0 {
        return Err(n);
    }
    Ok(buf[..n as usize]
        .split(|&b| b == b'\n')
        .filter(|l| !l.is_empty())
        .map(|l| {
            let s = core::str::from_utf8(l).unwrap_or("?");
            match s.strip_suffix('/') {
                Some(d) => (d.to_string(), true),
                None => (s.to_string(), false),
            }
        })
        .collect())
}

/// The bin's index: (name in the bin, original path).
pub fn origins(bin: &str) -> Vec<(String, String)> {
    let path = join(bin, INDEX);
    let fd = cyber_user::open(&path);
    if fd < 0 {
        return Vec::new();
    }
    let mut buf = alloc::vec![0u8; 16 * 1024];
    let n = cyber_user::read(fd, &mut buf).max(0) as usize;
    cyber_user::close(fd);
    core::str::from_utf8(&buf[..n])
        .unwrap_or("")
        .lines()
        .filter_map(|l| l.split_once('\t'))
        .map(|(a, b)| (a.to_string(), b.to_string()))
        .collect()
}

fn save_origins(bin: &str, list: &[(String, String)]) -> i64 {
    let path = join(bin, INDEX);
    let r = cyber_user::remove(&path);
    if r < 0 && r != cyber_user::E_NOT_FOUND {
        return r;
    }
    if list.is_empty() {
        return 0;
    }
    let mut text = String::new();
    for (a, b) in list {
        text.push_str(&format!("{}\t{}\n", a, b));
    }
    let r = cyber_user::create(&path, false);
    if r < 0 {
        return r;
    }
    let fd = cyber_user::open(&path);
    if fd < 0 {
        return fd;
    }
    let n = cyber_user::write(fd as u64, text.as_bytes());
    cyber_user::close(fd);
    if n == text.len() as i64 { 0 } else if n < 0 { n } else { -10 }
}

/// Moves `path` into its volume's bin; returns its new path. A name already in the bin gets " (2)", " (3)"...
pub fn move_to_bin(path: &str) -> Result<String, i64> {
    if in_bin(path) || volume(path) == path {
        return Err(-1);
    }
    let bin = bin_of(path);
    let r = cyber_user::create(&bin, true);
    if r < 0 && r != -7 {
        return Err(r);
    }
    let name = file_name(path);
    let mut dst = join(&bin, name);
    let mut i = 2;
    while cyber_user::stat(&dst) != cyber_user::E_NOT_FOUND {
        dst = join(&bin, &format!("{} ({})", name, i));
        i += 1;
        if i > 999 {
            return Err(-7);
        }
    }
    let r = cyber_user::rename(path, &dst);
    if r < 0 {
        return Err(r);
    }
    let mut list = origins(&bin);
    list.retain(|(a, _)| a != file_name(&dst));
    list.push((file_name(&dst).to_string(), path.to_string()));
    let _ = save_origins(&bin, &list); // without the line the item still restores, to the top of the volume
    Ok(dst)
}

/// Puts the bin item `item` (a path directly inside a bin) back where it came from; returns that place.
/// When the original folder is gone, the item goes to the top of the volume.
pub fn restore(item: &str) -> Result<String, i64> {
    let bin = parent(item);
    if file_name(bin) != BIN {
        return Err(-1);
    }
    let name = file_name(item);
    let mut list = origins(bin);
    let vol = volume(item);
    let mut to = list.iter().find(|(a, _)| a == name).map(|(_, b)| b.clone()).unwrap_or_else(|| join(vol, name));
    if cyber_user::stat(parent(&to)) != cyber_user::E_IS_DIR {
        to = join(vol, file_name(&to));
    }
    if cyber_user::stat(&to) != cyber_user::E_NOT_FOUND {
        return Err(-7);
    }
    let r = cyber_user::rename(item, &to);
    if r < 0 {
        return Err(r);
    }
    list.retain(|(a, _)| a != name);
    let _ = save_origins(bin, &list);
    Ok(to)
}

/// What a delete for good removed.
#[derive(Default, Clone, Copy)]
pub struct Count {
    pub files: u64,
    pub dirs: u64,
}

/// Deletes `path` for good (a folder with everything in it); 0 or a negative error.
pub fn remove_tree(path: &str, n: &mut Count) -> i64 {
    remove_at(path, cyber_user::stat(path) == cyber_user::E_IS_DIR, 0, n)
}

fn remove_at(path: &str, dir: bool, depth: usize, n: &mut Count) -> i64 {
    if !dir {
        let r = cyber_user::remove(path);
        if r >= 0 {
            n.files += 1;
        }
        return r;
    }
    if depth > MAX_DEPTH {
        return -1;
    }
    let names = match list_dir(path) {
        Ok(v) => v,
        Err(e) => return e,
    };
    for (name, d) in names {
        let r = remove_at(&join(path, &name), d, depth + 1, n);
        if r < 0 {
            return r;
        }
    }
    let r = cyber_user::remove(path);
    if r >= 0 {
        n.dirs += 1;
    }
    r
}

/// Deletes a bin item for good and drops its index line.
pub fn delete_item(item: &str, n: &mut Count) -> i64 {
    let r = remove_tree(item, n);
    let bin = parent(item);
    if r >= 0 && file_name(bin) == BIN {
        let mut list = origins(bin);
        list.retain(|(a, _)| a != file_name(item));
        let _ = save_origins(bin, &list);
    }
    r
}

/// Empties the bin `bin` (keeps the folder); 0 or a negative error.
pub fn empty(bin: &str, n: &mut Count) -> i64 {
    let names = match list_dir(bin) {
        Ok(v) => v,
        Err(e) => return e,
    };
    for (name, d) in names {
        let r = remove_at(&join(bin, &name), d, 0, n);
        if r < 0 {
            return r;
        }
    }
    0
}
