//! The script API, as the editor's reference shows it. This is the one
//! list: the sandbox's tests run a script on every cap combination and
//! check that each entry exists exactly where `availability` says.

use std::borrow::Cow;

use bizkit_core::hooks::{ActiveCapability, Caps};
use serde::Serialize;
use utoipa::ToSchema;

use crate::sandbox::{
    ASYNC_BUDGET, ASYNC_HARD, CAPABILITY_TIMEOUT, FETCH_TIMEOUT, MAX_ASYNC_INPUT_BYTES,
    MAX_CAPABILITY_ARG_BYTES, MAX_CAPABILITY_CALLS, MAX_CAPABILITY_RESULT_BYTES, MAX_ERROR_CHARS,
    MAX_FETCHES, MAX_LOG_CHARS, MAX_LOG_LINES, MAX_OUTPUT_BYTES, MAX_REQUEST_BYTES,
    MAX_RESPONSE_BYTES, MAX_SOURCE_BYTES, MAX_SYNC_INPUT_BYTES, SandboxConfig,
};

/// Where a member of the script API exists.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Availability {
    /// On every hook point.
    Always,
    /// Only on points whose caps include `secrets`.
    Secrets,
    /// Only on points whose caps include `fetch`.
    Fetch,
}

impl Availability {
    pub(crate) const fn allows(self, caps: Caps) -> bool {
        match self {
            Self::Always => true,
            Self::Secrets => caps.secrets,
            Self::Fetch => caps.fetch,
        }
    }
}

/// One member of the script API.
#[derive(Debug, Clone, Serialize, ToSchema)]
pub(crate) struct ScriptsApiEntry {
    /// The path a script reads it from, such as `ctx.fetch` or
    /// `crypto.hmac`.
    pub name: Cow<'static, str>,
    /// How to call it, such as `ctx.fetch(url, init?)`.
    pub signature: &'static str,
    /// What it does, with its limits.
    pub summary: &'static str,
    /// Where it exists.
    pub availability: Availability,
}

const fn entry(
    name: &'static str,
    signature: &'static str,
    summary: &'static str,
    availability: Availability,
) -> ScriptsApiEntry {
    ScriptsApiEntry { name: Cow::Borrowed(name), signature, summary, availability }
}

/// The members of `ctx`, the script's second argument. Registered script
/// capabilities add their own through the `extra` list of [`for_point`].
pub(crate) const CTX: &[ScriptsApiEntry] = &[
    entry(
        "ctx.log",
        "ctx.log(...values)",
        "Adds a line to the run's logs. Objects are written as JSON. `console.log` does the same.",
        Availability::Always,
    ),
    entry(
        "ctx.secrets",
        "ctx.secrets.NAME",
        "The project's secrets by name, as strings. Their values are removed from the logs, the output and the error. A secret that does not open with the instance key throws when read.",
        Availability::Secrets,
    ),
    entry(
        "ctx.fetch",
        "await ctx.fetch(url, { method?, headers?, body?, json?, form?, timeoutMs? })",
        "Sends an HTTP request to a public address and resolves with { status, ok, headers, text(), json() }. Pass one of body (a string), json or form. It does not follow redirects. It throws on a network error.",
        Availability::Fetch,
    ),
];

/// The globals every script has.
pub(crate) const GLOBALS: &[ScriptsApiEntry] = &[
    entry(
        "crypto.digest",
        "crypto.digest(alg, data, { encoding? })",
        "The hash of a string. alg is sha256 or sha1. encoding is hex (default) or base64.",
        Availability::Always,
    ),
    entry(
        "crypto.hmac",
        "crypto.hmac(alg, key, data, { keyEncoding?, encoding? })",
        "The HMAC of a string. keyEncoding is utf8 (default), hex or base64. encoding is hex (default) or base64.",
        Availability::Always,
    ),
    entry(
        "crypto.timingSafeEqual",
        "crypto.timingSafeEqual(a, b)",
        "Compares two strings in constant time. Use it for signatures.",
        Availability::Always,
    ),
    entry(
        "crypto.randomUUID",
        "crypto.randomUUID()",
        "A random version 4 UUID.",
        Availability::Always,
    ),
    entry(
        "encoding.base64Encode",
        "encoding.base64Encode(text, { url? })",
        "The base64 of a string. url gives the URL-safe alphabet without padding.",
        Availability::Always,
    ),
    entry(
        "encoding.base64Decode",
        "encoding.base64Decode(b64, { url? })",
        "The string a base64 text holds. It throws when the bytes are not UTF-8.",
        Availability::Always,
    ),
    entry(
        "encoding.hexEncode",
        "encoding.hexEncode(text)",
        "The hex of a string's UTF-8 bytes.",
        Availability::Always,
    ),
    entry(
        "encoding.hexDecode",
        "encoding.hexDecode(hex)",
        "The string a hex text holds. It throws when the bytes are not UTF-8.",
        Availability::Always,
    ),
    entry(
        "URL",
        "new URL(input, base?)",
        "Parses and edits a URL, as in the WHATWG standard.",
        Availability::Always,
    ),
    entry(
        "URLSearchParams",
        "new URLSearchParams(init?)",
        "Reads and builds a query string or form body. It takes a string, pairs or an object.",
        Availability::Always,
    ),
    entry(
        "console.log",
        "console.log(...values)",
        "The same as ctx.log. info, warn, error and debug are aliases.",
        Availability::Always,
    ),
];

/// One limit a run is under.
#[derive(Debug, Clone, Serialize, ToSchema)]
pub(crate) struct ScriptsApiLimit {
    /// What is limited, such as `Source`.
    pub name: &'static str,
    /// The limit, such as `64 KiB`.
    pub value: String,
}

fn limit(name: &'static str, value: impl Into<String>) -> ScriptsApiLimit {
    ScriptsApiLimit { name, value: value.into() }
}

/// The script API on one hook point.
#[derive(Debug, Clone, Serialize, ToSchema)]
pub(crate) struct ScriptsApi {
    /// The members of `ctx` the point gives.
    pub ctx: Vec<ScriptsApiEntry>,
    /// The globals, the same on every point.
    pub globals: Vec<ScriptsApiEntry>,
    /// What bounds a run on the point.
    pub limits: Vec<ScriptsApiLimit>,
}

/// The `ctx` entries of the capabilities a point gives, one per method.
pub(crate) fn capability_entries(capabilities: &[ActiveCapability]) -> Vec<ScriptsApiEntry> {
    capabilities
        .iter()
        .flat_map(|active| {
            active.capability.methods().iter().map(|method| ScriptsApiEntry {
                name: Cow::Owned(format!("ctx.{}.{}", active.name, method.name)),
                signature: method.signature,
                summary: method.summary,
                availability: Availability::Always,
            })
        })
        .collect()
}

/// The script API on a point with these caps. `budget_ms` is the sync
/// point's time budget, or `None` for an async point. `extra` holds the
/// `ctx` entries of the capabilities the point gives, from
/// [`capability_entries`]. The caller has already left out those that the
/// point or the workspace hides.
pub(crate) fn for_point(
    caps: Caps,
    budget_ms: Option<u64>,
    extra: &[ScriptsApiEntry],
) -> ScriptsApi {
    let ctx =
        CTX.iter().chain(extra).filter(|entry| entry.availability.allows(caps)).cloned().collect();
    ScriptsApi {
        ctx,
        globals: GLOBALS.to_vec(),
        limits: limits(caps, budget_ms, !extra.is_empty()),
    }
}

fn limits(caps: Caps, budget_ms: Option<u64>, capabilities: bool) -> Vec<ScriptsApiLimit> {
    let sync = budget_ms.is_some();
    let config = SandboxConfig::default();
    let mut list = vec![
        budget_ms.map_or_else(
            || {
                let (budget, hard) = (ASYNC_BUDGET.as_secs(), ASYNC_HARD.as_secs());
                limit("Time", format!("{budget} s, stopped at {hard} s"))
            },
            |ms| limit("Time", format!("{ms} ms")),
        ),
        limit(
            "Memory",
            format!("{} MiB", (if sync { config.sync } else { config.async_ }).memory >> 20),
        ),
        limit("Source", kib(MAX_SOURCE_BYTES)),
        limit("Input", kib(if sync { MAX_SYNC_INPUT_BYTES } else { MAX_ASYNC_INPUT_BYTES })),
        limit("Output", kib(MAX_OUTPUT_BYTES)),
        limit("Logs", format!("{MAX_LOG_LINES} lines of {MAX_LOG_CHARS} characters")),
        limit("Error", format!("{MAX_ERROR_CHARS} characters")),
    ];
    if caps.fetch {
        list.push(limit("ctx.fetch calls", format!("{MAX_FETCHES} per run")));
        list.push(limit("ctx.fetch time", format!("{} s each", FETCH_TIMEOUT.as_secs())));
        list.push(limit(
            "ctx.fetch size",
            format!("{} sent, {} received", kib(MAX_REQUEST_BYTES), kib(MAX_RESPONSE_BYTES)),
        ));
    }
    if capabilities {
        list.push(limit("Capability calls", format!("{MAX_CAPABILITY_CALLS} per run")));
        list.push(limit("Capability time", format!("{} s each", CAPABILITY_TIMEOUT.as_secs())));
        list.push(limit(
            "Capability size",
            format!(
                "{} argument, {} result",
                kib(MAX_CAPABILITY_ARG_BYTES),
                kib(MAX_CAPABILITY_RESULT_BYTES)
            ),
        ));
    }
    list
}

fn kib(bytes: usize) -> String {
    format!("{} KiB", bytes >> 10)
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;
    use std::sync::Arc;

    use bizkit_core::egress::RecordingHttp;
    use serde_json::json;

    use super::*;
    use crate::sandbox::{MAX_SYNC_BUDGET, RunRequest, Sandbox};

    const PROBE: &str = r"
export default function (input, ctx) {
  return input.paths.filter((path) => {
    const [head, ...rest] = path.split('.');
    let value = head === 'ctx' ? ctx : globalThis[head];
    for (const key of rest) value = value?.[key];
    return typeof value !== 'undefined';
  });
}";

    async fn present(sandbox: &Sandbox, caps: Caps, sync: bool) -> BTreeSet<String> {
        let paths: Vec<&str> = CTX.iter().chain(GLOBALS).map(|entry| &*entry.name).collect();
        let request = RunRequest {
            source: Arc::from(PROBE),
            input: json!({ "paths": paths }),
            secrets: caps.secrets.then(Default::default),
            unreadable_secrets: Vec::new(),
            fetch: caps.fetch,
            capabilities: None,
        };
        let report = if sync {
            sandbox.run_sync(request, MAX_SYNC_BUDGET).await
        } else {
            sandbox.run_async(request).await
        };
        let found = report.output.clone().unwrap_or_default();
        serde_json::from_value(found).unwrap_or_else(|_| panic!("probe failed: {report:?}"))
    }

    #[tokio::test]
    async fn every_entry_exists_in_a_run_exactly_where_it_is_listed() {
        let sandbox = Sandbox::new(Arc::new(RecordingHttp::new()));
        for sync in [true, false] {
            for (secrets, fetch) in [(false, false), (true, false), (false, true), (true, true)] {
                let caps = Caps { secrets, fetch };
                let api = for_point(caps, sync.then_some(50), &[]);
                let listed: BTreeSet<String> = api
                    .ctx
                    .iter()
                    .chain(&api.globals)
                    .map(|e| e.name.clone().into_owned())
                    .collect();
                let found = present(&sandbox, caps, sync).await;
                assert_eq!(found, listed, "sync={sync} caps={caps:?}");
            }
        }
    }

    #[test]
    fn extra_entries_show_on_the_point() {
        const CUSTOM: ScriptsApiEntry =
            entry("ctx.custom", "ctx.custom()", "A capability.", Availability::Always);
        let api = for_point(Caps::default(), Some(50), &[CUSTOM]);
        assert_eq!(api.ctx.iter().map(|e| &*e.name).collect::<Vec<_>>(), ["ctx.log", "ctx.custom"]);
    }

    #[test]
    fn limits_follow_the_point_kind() {
        let names = |api: &ScriptsApi| api.limits.iter().map(|l| l.name).collect::<Vec<_>>();
        let sync = for_point(Caps::default(), Some(50), &[]);
        assert!(!names(&sync).iter().any(|name| name.starts_with("ctx.fetch")));
        assert_eq!(sync.limits[0].value, "50 ms");
        let fetching = for_point(Caps { secrets: false, fetch: true }, None, &[]);
        assert!(names(&fetching).contains(&"ctx.fetch calls"));
        assert_eq!(fetching.limits[0].value, "10 s, stopped at 15 s");
    }
}
