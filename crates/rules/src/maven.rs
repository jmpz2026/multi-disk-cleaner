//! Tells apart Maven artifacts that can be downloaded again from the ones installed by hand.

/// Files that carry an artifact. Checksums and `.lastUpdated` markers do not.
fn is_artifact(name: &str) -> bool {
    [".jar", ".pom", ".war", ".ear", ".aar", ".zip", ".module", ".klib", ".so", ".dll", ".exe", ".tar.gz"]
        .iter()
        .any(|x| name.ends_with(x))
}

/// Maven keeps a `x-SNAPSHOT.jar` copy of each downloaded `x-20260121.190037-118.jar` and
/// lists only the second one.
fn is_copy_of(snapshot: &str, listed: &str) -> bool {
    let Some((base, tail)) = snapshot.split_once("-snapshot") else { return false };
    let Some(stamp) = listed.strip_prefix(base).and_then(|l| l.strip_prefix('-')?.strip_suffix(tail)) else { return false };
    let digits = |s: &str, n: usize| (n == 0 || s.len() == n) && !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
    let Some((date, rest)) = stamp.split_once('.') else { return false };
    let Some((time, build)) = rest.split_once('-') else { return false };
    digits(date, 8) && digits(time, 6) && digits(build, 0)
}

/// True if the version folder holds an artifact without a known remote origin.
/// `names` are the lowercase file names of the folder. `marker` is the text of
/// `_remote.repositories`, `None` when it is missing or cannot be read.
///
/// Marker lines are `file>repository=`. An empty repository means a local install.
pub fn is_local(names: &[String], marker: Option<&str>) -> bool {
    let artifacts: Vec<&String> = names.iter().filter(|n| is_artifact(n)).collect();
    if artifacts.is_empty() {
        return false;
    }
    if names.iter().any(|n| n == "maven-metadata-local.xml") {
        return true;
    }
    let Some(marker) = marker else { return true };
    let lines: Vec<(String, &str)> = marker
        .lines()
        .filter(|l| !l.starts_with('#'))
        .filter_map(|l| l.trim().strip_suffix('=')?.rsplit_once('>'))
        .map(|(f, repo)| (f.to_lowercase(), repo.trim()))
        .collect();
    artifacts.iter().any(|a| {
        let mut origins = lines.iter().filter(|(f, _)| f == *a).map(|(_, r)| *r).peekable();
        if origins.peek().is_none() {
            return !lines.iter().any(|(f, repo)| !repo.is_empty() && is_copy_of(a, f));
        }
        origins.any(str::is_empty)
    })
}

#[cfg(test)]
mod tests {
    use super::is_local;

    fn names(n: &[&str]) -> Vec<String> {
        n.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn only_a_complete_remote_marker_counts() {
        let n = names(&["a-1.jar", "a-1.pom", "a-1.jar.sha1", "_remote.repositories"]);
        assert!(!is_local(&n, Some("#NOTE\r\nA-1.jar>central=\r\nA-1.pom>central=\r\n")));
        assert!(is_local(&n, Some("a-1.jar>=\na-1.pom>=\n")));
        assert!(is_local(&n, Some("a-1.jar>central=\na-1.pom>=\n")), "local parent pom");
        assert!(is_local(&n, Some("a-1.jar>central=\na-1.jar>=\na-1.pom>central=\n")), "installed over a download");
        assert!(is_local(&n, Some("a-1.pom>central=\n")), "jar not listed");
        assert!(is_local(&n, Some("garbage")));
        assert!(is_local(&n, None));
        assert!(!is_local(&names(&["a.lastupdated"]), None));
    }

    #[test]
    fn downloaded_snapshots_are_remote_and_installed_ones_are_not() {
        let n = names(&["a-1-snapshot.jar", "a-1-20260121.190037-118.jar"]);
        assert!(!is_local(&n, Some("a-1-20260121.190037-118.jar>repo=\n")));
        assert!(is_local(&n, Some("a-1-20260121.190037-118.jar>repo=\na-1-SNAPSHOT.jar>=\n")));
        let other = names(&["a-1-snapshot-sources.jar", "a-1-20260121.190037-118.jar"]);
        assert!(is_local(&other, Some("a-1-20260121.190037-118.jar>repo=\n")), "different file");
    }
}
