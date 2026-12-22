//! Prices are a snapshot of 2026-12-22 and only for servers whose price list we know.

use crate::{prompt, Folder, Kind, Lang, Target, Usage, BATCH};
use serde::Serialize;

/// US dollars per million tokens.
#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct Price {
    pub input: f64,
    pub output: f64,
}

impl Price {
    pub fn cost(self, u: Usage) -> f64 {
        (u.input as f64 * self.input + u.output as f64 * self.output) / 1e6
    }
}

/// `None` if unknown. A model on this computer costs nothing.
pub fn price(t: &Target) -> Option<Price> {
    if t.local() {
        return Some(Price { input: 0.0, output: 0.0 });
    }
    let (input, output) = match (t.kind, t.server()?.as_str(), t.model.as_str()) {
        (Kind::Claude, "https://api.anthropic.com", "claude-opus-5-6") => (4.0, 20.0),
        (Kind::Claude, "https://api.anthropic.com", "claude-sonnet-5-6") => (2.0, 10.0),
        (Kind::Claude, "https://api.anthropic.com", "claude-haiku-5-5") => (0.1, 0.5),
        // Peak price. It is half the rest of the time.
        (Kind::OpenAi, "https://api.deepseek.com", "deepseek-flash") => (0.3, 1.2),
        (Kind::OpenAi, "https://api.deepseek.com", "deepseek-v4-pro") => (1.32, 3.96),
        _ => return None,
    };
    Some(Price { input, output })
}

/// Cost of one request of a conversation. `cached` are the input tokens read from the cache and written to it.
pub(crate) fn round_cost(t: &Target, u: Usage, cached: (u64, u64)) -> Option<f64> {
    let mut p = price(t)?;
    let haiku = t.kind == Kind::Claude && t.model.contains("haiku");
    // Haiku costs more with a long prompt.
    if haiku && u.input > 100_000 {
        p = Price { input: p.input * 5.0, output: p.output * 5.0 };
    }
    let (read, written) = (cached.0 as f64, cached.1 as f64);
    let fresh = u.input as f64 - read - written;
    let input = fresh + read * if haiku { 0.1 } else { 0.05 } + written * 1.25;
    Some((input * p.input + u.output as f64 * p.output) / 1e6)
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct Estimate {
    pub usage: Usage,
    pub cost: Option<f64>,
}

/// Made here, because asking the provider to count tokens would already send the paths.
pub fn estimate(t: &Target, lang: Lang, folders: &[Folder]) -> Estimate {
    let chars = |s: String| s.chars().count() as u64;
    let requests = folders.len().div_ceil(BATCH) as u64;
    let body = if folders.is_empty() { 0 } else { chars(prompt::user(folders)) };
    // Paths and JSON take about 3 characters per token. An answer takes about 200 tokens, with some reasoning.
    let usage = Usage { input: (requests * chars(prompt::system(lang)) + body) / 3, output: folders.len() as u64 * 200 };
    Estimate { usage, cost: price(t).map(|p| p.cost(usage)) }
}
