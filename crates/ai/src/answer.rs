//! The answer is untrusted text. Each entry must match a folder that was sent.

use crate::{Advice, Error, Folder};
use serde::Deserialize;
use serde_json::Value;
use std::collections::HashMap;

const LONGEST: usize = 600;

/// Control characters and the marks that reorder text could disguise a path or a sentence.
pub(crate) fn hidden(c: char) -> bool {
    c.is_control() || matches!(c, '\u{200B}'..='\u{200F}' | '\u{202A}'..='\u{202E}' | '\u{2060}'..='\u{2069}' | '\u{FEFF}')
}

fn valid(a: &Advice) -> bool {
    let texts = [&a.what, &a.program, &a.consequence];
    !a.what.trim().is_empty()
        && !a.consequence.trim().is_empty()
        && texts.iter().all(|t| t.chars().count() <= LONGEST && !t.chars().any(hidden))
}

/// Entries that do not hold up are left out. An error means the whole text is useless.
pub fn read(text: &str, sent: &[Folder]) -> Result<Vec<(u32, Advice)>, Error> {
    #[derive(Deserialize)]
    struct Whole {
        folders: Vec<Value>,
    }
    // Some local models wrap the JSON in a code block.
    let json = text.find('{').zip(text.rfind('}')).and_then(|(a, b)| text.get(a..=b)).ok_or(Error::BadAnswer)?;
    let whole: Whole = serde_json::from_str(json).map_err(|_| Error::BadAnswer)?;
    let id = |v: &Value| v.get("id").and_then(Value::as_u64);
    let mut times: HashMap<u64, usize> = HashMap::new();
    for i in whole.folders.iter().filter_map(id) {
        *times.entry(i).or_default() += 1;
    }
    let mut out = Vec::new();
    for v in whole.folders {
        let Some(i) = id(&v) else { continue };
        // Two answers for one folder: neither can be trusted.
        let Some(f) = sent.iter().find(|f| u64::from(f.id) == i).filter(|_| times[&i] == 1) else { continue };
        if let Some(a) = serde_json::from_value::<Advice>(v).ok().filter(valid) {
            out.push((f.id, a));
        }
    }
    Ok(out)
}
