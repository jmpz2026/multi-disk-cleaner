//! Rule format. Our own rules live in `rules/*.toml` and are built into the program.

use serde::{Deserialize, Serialize};

/// Ordered from least to most cautious.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Verdict {
    Safe,
    Review,
    Keep,
}

#[derive(Clone, Debug, Default, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Text {
    pub es: String,
    pub en: String,
}

/// Fixed list. A rule can only name one of these, never write its own command line.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Command {
    NpmCacheClean,
    PipCachePurge,
    NugetClear,
    GoModcache,
    DockerPrune,
}

impl Command {
    pub fn line(self) -> (&'static str, &'static [&'static str]) {
        match self {
            Command::NpmCacheClean => ("npm", &["cache", "clean", "--force"]),
            Command::PipCachePurge => ("pip", &["cache", "purge"]),
            Command::NugetClear => ("dotnet", &["nuget", "locals", "all", "--clear"]),
            Command::GoModcache => ("go", &["clean", "-modcache"]),
            Command::DockerPrune => ("docker", &["system", "prune", "--force"]),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Check {
    Maven,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Rule {
    pub id: String,
    pub verdict: Verdict,
    pub title: Text,
    /// What happens if it is deleted.
    pub effect: Text,
    /// How it comes back. Required for `safe`.
    pub regen: Option<Text>,
    pub command: Option<Command>,

    /// Fixed places, with `%Var%` at the start and `*` inside a name.
    #[serde(default)]
    pub paths: Vec<String>,
    /// Or a folder name found anywhere outside application data.
    pub dir: Option<String>,
    /// For `dir`: at least one must be next to it.
    #[serde(default)]
    pub sibling: Vec<String>,
    /// For `dir`: none may be next to it.
    #[serde(default)]
    pub no_sibling: Vec<String>,
    /// For `dir`: at least one must be inside.
    #[serde(default)]
    pub child: Vec<String>,

    /// If something inside must stay, the rest can still be deleted.
    #[serde(default)]
    pub partial: bool,
    /// Skip anything changed in the last N days. With `partial`, this is decided once for each item
    /// directly inside the path, so a folder in use is never split.
    #[serde(default)]
    pub min_age_days: u32,
    pub check: Option<Check>,

    /// Imported from a list we have not verified. Set by the importer, not by TOML.
    #[serde(skip)]
    pub external: bool,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct File {
    rule: Vec<Rule>,
}

pub fn parse(text: &str) -> Result<Vec<Rule>, String> {
    let rules = toml::from_str::<File>(text).map_err(|e| e.to_string())?.rule;
    for r in &rules {
        let fail = |m: &str| Err(format!("rule {}: {m}", r.id));
        if r.paths.is_empty() == r.dir.is_none() {
            return fail("needs either paths or dir");
        }
        if r.dir.is_some() && r.sibling.is_empty() && r.child.is_empty() {
            return fail("a folder name alone is not enough evidence");
        }
        if r.verdict == Verdict::Safe && r.regen.is_none() {
            return fail("safe needs regen");
        }
        let texts = [Some(&r.title), Some(&r.effect), r.regen.as_ref()];
        if texts.into_iter().flatten().any(|t| t.es.is_empty() || t.en.is_empty()) {
            return fail("empty text");
        }
    }
    Ok(rules)
}

/// The rules shipped with the program.
pub fn builtin() -> Vec<Rule> {
    [include_str!("../../../rules/dev.toml"), include_str!("../../../rules/windows.toml")]
        .iter()
        .flat_map(|t| parse(t).expect("built-in rules are checked by tests"))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builtin_rules_are_valid_and_unique() {
        let r = builtin();
        let ids: std::collections::HashSet<_> = r.iter().map(|r| &r.id).collect();
        assert_eq!(ids.len(), r.len());
    }

    #[test]
    fn rejects_weak_or_unknown_rules() {
        let base = "[[rule]]\nid='x'\nverdict='review'\ntitle={es='a',en='a'}\neffect={es='a',en='a'}\n";
        assert!(parse(&format!("{base}dir='build'\nsibling=['pom.xml']")).is_ok());
        assert!(parse(&format!("{base}dir='build'")).is_err());
        assert!(parse(base).is_err());
        assert!(parse(&format!("{base}paths=['C:\\x']\ncommand='format c:'")).is_err());
        assert!(parse(&format!("{base}paths=['C:\\x']\nexternal=true")).is_err());
        assert!(parse(&format!("{base}paths=['C:\\x']").replace("review", "safe")).is_err());
    }
}
