//! Broad content types for the treemap colors.

use mdc_scanner::tree::Tree;
use serde::Serialize;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Programs,
    Media,
    Code,
    Other,
}

const ALL: [Kind; 4] = [Kind::Programs, Kind::Media, Kind::Code, Kind::Other];

/// Everything inside one of these folders counts as the same type.
fn folder(name: &str, depth: usize) -> Option<Kind> {
    let n = name.to_lowercase();
    match n.as_str() {
        "windows" | "program files" | "program files (x86)" if depth == 1 => Some(Kind::Programs),
        "node_modules" | ".git" | ".gradle" | ".cargo" | ".m2" | ".nuget" | ".venv" | "site-packages" => Some(Kind::Code),
        _ => None,
    }
}

fn file(name: &str) -> Kind {
    let ext = name.rsplit_once('.').map_or(String::new(), |x| x.1.to_lowercase());
    match ext.as_str() {
        "exe" | "dll" | "msi" | "msix" | "sys" | "cab" | "msp" | "pak" => Kind::Programs,
        "jpg" | "jpeg" | "png" | "gif" | "webp" | "heic" | "raw" | "cr2" | "nef" | "tif" | "tiff" | "psd" | "mp4" | "mkv"
        | "mov" | "avi" | "webm" | "wmv" | "m4v" | "mts" => Kind::Media,
        "rs" | "js" | "ts" | "tsx" | "jsx" | "java" | "class" | "jar" | "py" | "pyc" | "go" | "c" | "h" | "cpp" | "hpp"
        | "cs" | "rlib" | "rmeta" | "pdb" | "obj" | "lib" | "o" | "whl" | "map" | "json" | "xml" | "html" | "css" => Kind::Code,
        _ => Kind::Other,
    }
}

struct Frame {
    node: u32,
    next: usize,
    forced: Option<Kind>,
    sum: [u64; 4],
}

/// Type with most bytes for every node. Uses its own stack: folders can be very deep.
pub fn dominant(tree: &Tree) -> Vec<Kind> {
    let mut out = vec![Kind::Other; tree.len()];
    let mut stack = vec![Frame { node: 0, next: 0, forced: None, sum: [0; 4] }];
    while let Some(f) = stack.last_mut() {
        if let Some(&kid) = tree.children(f.node).get(f.next) {
            f.next += 1;
            let forced = f.forced;
            let name = tree.name(kid);
            if tree.is_dir(kid) {
                let forced = forced.or_else(|| folder(name, stack.len()));
                stack.push(Frame { node: kid, next: 0, forced, sum: [0; 4] });
            } else {
                let k = forced.unwrap_or_else(|| file(name));
                out[kid as usize] = k;
                f.sum[k as usize] += tree.entry(kid).alloc;
            }
            continue;
        }
        let f = stack.pop().expect("not empty");
        let top = (0..4).max_by_key(|&i| f.sum[i]).unwrap_or(3);
        out[f.node as usize] = f.forced.unwrap_or(ALL[top]);
        if let Some(up) = stack.last_mut() {
            for i in 0..4 {
                up.sum[i] += f.sum[i];
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use mdc_scanner::tree::{flags, Builder, Entry};

    #[test]
    fn folders_take_the_type_with_most_bytes() {
        let mut b = Builder::new("C:\\");
        let mut add = |name: &str, parent, alloc, dir| {
            let flags = if dir { flags::DIR } else { 0 };
            b.push(name, Entry { parent, alloc, size: alloc, flags, ..Default::default() })
        };
        let win = add("Windows", 0, 0, true);
        let photo = add("a.JPG", win, 9, false);
        let mine = add("mine", 0, 0, true);
        add("b.mp4", mine, 5, false);
        let modules = add("node_modules", mine, 0, true);
        let readme = add("readme.md", modules, 3, false);
        let empty = add("empty", 0, 0, true);
        let k = dominant(&b.finish());
        let of = |i: u32| k[i as usize];
        assert_eq!((of(win), of(photo)), (Kind::Programs, Kind::Programs));
        assert_eq!((of(mine), of(modules), of(readme)), (Kind::Media, Kind::Code, Kind::Code));
        assert_eq!(of(empty), Kind::Other);
    }
}
