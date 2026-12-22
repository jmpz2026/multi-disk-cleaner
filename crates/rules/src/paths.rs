//! Path text handling. Every comparison in this crate uses the normalized form.

use windows_sys::Win32::Storage::FileSystem::GetLongPathNameW;

/// Lowercase absolute path without prefix, `.`, `..` or trailing separators: `c:\users\ana`.
/// A drive root is `c:`. Returns `None` for anything else (relative, network, streams).
pub fn normalize(path: &str) -> Option<String> {
    let p = path.replace('/', "\\");
    let p = p.strip_prefix(r"\\?\").or_else(|| p.strip_prefix(r"\\.\")).unwrap_or(&p);
    let mut parts = p.split('\\');
    let drive = parts.next()?;
    let b = drive.as_bytes();
    if b.len() != 2 || !b[0].is_ascii_alphabetic() || b[1] != b':' {
        return None;
    }
    if p.len() == 2 && path.len() == 2 {
        // "C:" alone means the current folder of that drive, not its root.
        return None;
    }
    let mut out: Vec<String> = Vec::new();
    for part in parts {
        match part {
            "" | "." => {}
            ".." => {
                out.pop();
            }
            _ => {
                // Win32 drops trailing dots and spaces, so "Windows." opens "Windows".
                let t = part.trim_end_matches(['.', ' ']);
                if t.is_empty() || t.contains(':') {
                    return None;
                }
                out.push(t.to_lowercase());
            }
        }
    }
    let mut s = drive.to_lowercase();
    for part in out {
        s.push('\\');
        s.push_str(&part);
    }
    Some(s)
}

/// Like `normalize`, but asks Windows to expand 8.3 names such as `PROGRA~1`.
/// `None` when a possible short name cannot be expanded.
pub fn resolve(path: &str) -> Option<String> {
    let n = normalize(path)?;
    if !n.contains('~') {
        return Some(n);
    }
    let w: Vec<u16> = r"\\?\".encode_utf16().chain(n.encode_utf16()).chain([0]).collect();
    let mut buf = vec![0u16; 32768];
    let len = unsafe { GetLongPathNameW(w.as_ptr(), buf.as_mut_ptr(), buf.len() as u32) } as usize;
    if len == 0 || len >= buf.len() {
        return None;
    }
    normalize(&String::from_utf16(&buf[..len]).ok()?)
}

/// `*` and `?` on one name. Both sides must already be lowercase.
pub fn glob(pattern: &str, name: &str) -> bool {
    if pattern == "*" || pattern == "*.*" {
        return true;
    }
    let (p, n): (Vec<char>, Vec<char>) = (pattern.chars().collect(), name.chars().collect());
    let (mut i, mut j) = (0, 0);
    let mut star: Option<(usize, usize)> = None;
    while j < n.len() {
        if i < p.len() && p[i] == '*' {
            star = Some((i, j));
            i += 1;
        } else if i < p.len() && (p[i] == '?' || p[i] == n[j]) {
            i += 1;
            j += 1;
        } else if let Some((si, sj)) = star {
            star = Some((si, sj + 1));
            i = si + 1;
            j = sj + 1;
        } else {
            return false;
        }
    }
    p[i..].iter().all(|&c| c == '*')
}

pub fn is_glob(s: &str) -> bool {
    s.contains(['*', '?'])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_disguised_paths() {
        for p in [r"C:\Windows", r"\\?\c:\WINDOWS\", "C:/Windows/.", r"C:\Users\..\Windows", r"C:\Windows. ", r"\\.\C:\windows"] {
            assert_eq!(normalize(p).as_deref(), Some(r"c:\windows"), "{p}");
        }
        assert_eq!(normalize(r"C:\").as_deref(), Some("c:"));
        assert_eq!(normalize(r"C:\..\..").as_deref(), Some("c:"));
        for p in ["", "C:", "Windows", r"\Windows", r"\\server\share\x", r"\\?\UNC\server\x", r"C:\a:stream", r"C:Windows"] {
            assert_eq!(normalize(p), None, "{p}");
        }
    }

    #[test]
    fn short_names_are_expanded_or_refused() {
        assert_eq!(resolve(r"C:\no-such~1\x"), None);
        // Only checked where the volume has 8.3 names.
        if std::path::Path::new(r"C:\PROGRA~1").exists() {
            assert!(resolve(r"C:\PROGRA~1").unwrap().starts_with(r"c:\program files"));
        }
    }

    #[test]
    fn globs() {
        assert!(glob("*.log", "a.log") && !glob("*.log", "a.log2") && glob("*.log*", "a.log2"));
        assert!(glob("chrome*", "chrome") && glob("a*b*c", "aXbYbZc".to_lowercase().as_str()));
        assert!(glob("?:", "c:") && glob("*.*", "noext") && !glob("a", "ab") && !glob("ab", "a"));
    }
}
