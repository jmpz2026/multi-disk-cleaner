use crate::{prompt, Error, Usage};
use anthropic::types::beta::messages::{
    BetaEffortLevel, BetaFallbacksParam, BetaJsonOutputFormat, BetaMessageParam, BetaOutputConfig, BetaStopReason, BetaUsage, MessageCreateParams,
};
use anthropic::{ApiErrorKind, CallError};
use reqwest::{redirect::Policy, StatusCode, Url};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::time::Duration;

/// A model on this computer can be slow.
const PATIENCE: Duration = Duration::from_secs(600);
const CONNECT: Duration = Duration::from_secs(15);
/// The list of models is short, and the user is waiting for it.
const LIST: Duration = Duration::from_secs(20);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Claude,
    /// Any server with the chat completions interface of OpenAI.
    OpenAi,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Target {
    pub kind: Kind,
    pub base_url: String,
    pub model: String,
}

impl Target {
    /// Only HTTPS, or plain HTTP to this computer. No user name, query or fragment.
    fn url(&self) -> Option<Url> {
        let u = Url::parse(self.base_url.trim()).ok()?;
        let plain = u.username().is_empty() && u.password().is_none() && u.query().is_none() && u.fragment().is_none();
        let allowed = u.scheme() == "https" || u.scheme() == "http" && here(&u);
        (plain && allowed && u.host_str().is_some()).then_some(u)
    }

    /// Scheme, host and port. Keys and the privacy notice belong to it.
    pub fn server(&self) -> Option<String> {
        self.url().map(|u| u.origin().ascii_serialization())
    }

    pub fn local(&self) -> bool {
        self.url().is_some_and(|u| here(&u))
    }
}

fn here(u: &Url) -> bool {
    matches!(u.host_str(), Some("localhost" | "127.0.0.1" | "[::1]"))
}

/// What came back, and what it used even if it was no good.
pub(crate) type Reply = (Usage, Result<String, Error>);

pub(crate) enum Client {
    Claude { client: anthropic::Client, model: String },
    OpenAi { client: reqwest::Client, url: String, model: String, key: Option<String> },
}

impl Client {
    pub fn new(t: &Target, key: Option<&str>) -> Result<Client, Error> {
        let url = t.url().ok_or(Error::BadUrl)?;
        let base = url.as_str().trim_end_matches('/').to_string();
        let model = t.model.trim().to_string();
        if model.is_empty() {
            return Err(Error::ModelNotFound);
        }
        let key = key.map(str::trim).filter(|k| !k.is_empty());
        if key.is_none() && !t.local() {
            return Err(Error::NoKey);
        }
        Ok(match t.kind {
            Kind::Claude => {
                // The builder reads no environment variables, so nothing can move the server.
                let client = anthropic::Client::builder()
                    .api_key(key.ok_or(Error::NoKey)?)
                    .base_url(base)
                    .max_redirects(0)
                    .timeout(PATIENCE)
                    .build()
                    .map_err(|_| Error::BadKey)?;
                Client::Claude { client, model }
            }
            Kind::OpenAi => {
                // A redirect could take the key and the paths somewhere else.
                let client = reqwest::Client::builder().redirect(Policy::none()).timeout(PATIENCE).connect_timeout(CONNECT);
                let client = client.build().map_err(|_| Error::Unreachable)?;
                Client::OpenAi { client, url: format!("{base}/chat/completions"), model, key: key.map(str::to_string) }
            }
        })
    }

    pub async fn ask(&self, system: &str, user: &str) -> Reply {
        match self {
            Client::Claude { client, model } => claude(client, model, system, user).await,
            Client::OpenAi { client, url, model, key } => openai(client, url, model, key.as_deref(), system, user).await,
        }
    }
}

pub(crate) fn claude_params(model: &str, messages: Vec<BetaMessageParam>, system: &str) -> MessageCreateParams {
    let params = MessageCreateParams::new(model, messages, 16_000).system(system);
    // Haiku has no server-side fallback.
    if model.contains("haiku") {
        return params;
    }
    params.add_beta("server-side-fallback-2026-07-01").fallbacks(BetaFallbacksParam::Default)
}

/// The input includes what was read from the cache or written to it.
pub(crate) fn claude_usage(u: &BetaUsage) -> Usage {
    let n = |v: i64| v.max(0) as u64;
    let cached = n(u.cache_creation_input_tokens.unwrap_or(0)) + n(u.cache_read_input_tokens.unwrap_or(0));
    Usage { input: n(u.input_tokens) + cached, output: n(u.output_tokens) }
}

async fn claude(client: &anthropic::Client, model: &str, system: &str, user: &str) -> Reply {
    let output = BetaOutputConfig::new().effort(BetaEffortLevel::Low).format(BetaJsonOutputFormat::new(prompt::schema()));
    let params = claude_params(model, vec![BetaMessageParam::user(user)], system).output_config(output);
    let m = match client.beta().messages().create(params).await {
        Ok(m) => m,
        Err(e) => return (Usage::default(), Err(claude_error(&e))),
    };
    let usage = claude_usage(&m.usage);
    let text = match m.stop_reason {
        Some(BetaStopReason::EndTurn) => Ok(m.text()),
        Some(BetaStopReason::Refusal) => Err(Error::Refused),
        Some(BetaStopReason::MaxTokens | BetaStopReason::ModelContextWindowExceeded) => Err(Error::CutOff),
        _ => Err(Error::BadAnswer),
    };
    (usage, text)
}

pub(crate) fn claude_error(e: &CallError) -> Error {
    match e {
        CallError::Api(a) => match a.kind() {
            ApiErrorKind::RateLimit | ApiErrorKind::Overloaded => Error::RateLimit,
            _ => by_status(a.status().as_u16()),
        },
        CallError::Timeout(_) => Error::Timeout,
        CallError::Connection(_) => Error::Unreachable,
        CallError::Request(_) => Error::BadKey,
        _ => Error::BadAnswer,
    }
}

fn by_status(s: u16) -> Error {
    match s {
        401 | 403 => Error::BadKey,
        402 => Error::NoCredit,
        404 => Error::ModelNotFound,
        408 | 504 => Error::Timeout,
        429 | 529 => Error::RateLimit,
        s => Error::Http(s),
    }
}

pub(crate) struct Failed {
    pub error: Error,
    /// 0 if there was no answer.
    pub status: u16,
    /// Text of the server. It must not leave this crate.
    pub body: String,
}

impl From<Error> for Failed {
    fn from(error: Error) -> Failed {
        Failed { error, status: 0, body: String::new() }
    }
}

/// Sends one request, and waits and repeats it if the server is busy.
pub(crate) async fn post(client: &reqwest::Client, url: &str, key: Option<&str>, body: &Value) -> Result<Value, Failed> {
    let mut waits = 0;
    loop {
        let mut r = client.post(url).json(body);
        if let Some(k) = key {
            r = r.bearer_auth(k);
        }
        let r = r.send().await.map_err(|e| if e.is_timeout() { Error::Timeout } else { Error::Unreachable })?;
        let status = r.status();
        if (status == StatusCode::TOO_MANY_REQUESTS || status == StatusCode::SERVICE_UNAVAILABLE) && waits < 2 {
            waits += 1;
            let asked = r.headers().get("retry-after").and_then(|v| v.to_str().ok()?.parse::<u64>().ok());
            tokio::time::sleep(Duration::from_secs(asked.unwrap_or(2 * waits).min(30))).await;
            continue;
        }
        if !status.is_success() {
            let status = status.as_u16();
            return Err(Failed { error: by_status(status), status, body: r.text().await.unwrap_or_default() });
        }
        return r.json().await.map_err(|e| if e.is_timeout() { Error::Timeout } else { Error::BadAnswer }.into());
    }
}

/// Parts of the names that OpenAI gives to models that cannot chat.
const NOT_CHAT: &[&str] = &["whisper", "tts", "dall-e", "image", "audio", "realtime", "transcribe", "moderation", "sora", "babbage", "davinci"];

/// The models that the server offers. Only the key is sent. The model of the target is not used.
pub async fn models(t: &Target, key: Option<&str>) -> Result<Vec<String>, Error> {
    let url = t.url().ok_or(Error::BadUrl)?;
    let key = key.map(str::trim).filter(|k| !k.is_empty());
    if key.is_none() && !t.local() {
        return Err(Error::NoKey);
    }
    let base = url.as_str().trim_end_matches('/');
    // A redirect could take the key somewhere else.
    let client = reqwest::Client::builder().redirect(Policy::none()).timeout(LIST).connect_timeout(CONNECT);
    let client = client.build().map_err(|_| Error::Unreachable)?;
    let r = match t.kind {
        Kind::Claude => client.get(format!("{base}/v1/models?limit=1000")).header("anthropic-version", "2023-06-01").header("x-api-key", key.unwrap_or_default()),
        Kind::OpenAi => client.get(format!("{base}/models")),
    };
    let r = match key {
        Some(k) if t.kind == Kind::OpenAi => r.bearer_auth(k),
        _ => r,
    };
    let failed = |e: reqwest::Error| if e.is_timeout() { Error::Timeout } else if e.is_builder() { Error::BadKey } else { Error::Unreachable };
    let r = r.send().await.map_err(failed)?;
    match r.status().as_u16() {
        200..=299 => {}
        404 | 405 => return Err(Error::NoModels),
        s => return Err(by_status(s)),
    }
    let list: Value = r.json().await.map_err(|e| if e.is_timeout() { Error::Timeout } else { Error::NoModels })?;
    let openai = t.server().as_deref() == Some("https://api.openai.com");
    let chats = |id: &str| !id.is_empty() && !id.contains("embed") && !(openai && NOT_CHAT.iter().any(|n| id.contains(n)));
    let mut ids: Vec<String> = list["data"].as_array().into_iter().flatten().filter_map(|m| m["id"].as_str()).filter(|id| chats(id)).map(str::to_string).collect();
    // Claude gives the newest first.
    if t.kind == Kind::OpenAi {
        ids.sort_unstable();
        ids.dedup();
    }
    if ids.is_empty() {
        return Err(Error::NoModels);
    }
    Ok(ids)
}

async fn openai(client: &reqwest::Client, url: &str, model: &str, key: Option<&str>, system: &str, user: &str) -> Reply {
    let mut body = json!({
        "model": model,
        "messages": [{"role": "system", "content": system}, {"role": "user", "content": user}],
        "response_format": {"type": "json_object"},
        "stream": false,
    });
    let mut answer = post(client, url, key, &body).await;
    // Not every server knows the JSON mode. The answer is checked here anyway.
    if answer.as_ref().is_err_and(|f| f.status == 400) {
        body.as_object_mut().expect("an object").remove("response_format");
        answer = post(client, url, key, &body).await;
    }
    let answer = match answer {
        Ok(v) => v,
        Err(f) => return (Usage::default(), Err(f.error)),
    };
    let n = |k: &str| answer["usage"][k].as_u64().unwrap_or(0);
    let usage = Usage { input: n("prompt_tokens"), output: n("completion_tokens") };
    let choice = &answer["choices"][0];
    let text = match choice["finish_reason"].as_str() {
        Some("length") => Err(Error::CutOff),
        Some("content_filter") => Err(Error::Refused),
        _ if choice["message"]["refusal"].is_string() => Err(Error::Refused),
        _ => choice["message"]["content"].as_str().map(str::to_string).ok_or(Error::BadAnswer),
    };
    (usage, text)
}
