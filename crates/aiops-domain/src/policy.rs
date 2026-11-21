//! Privacy by default (invariant 6, D-006, D-014): a default-deny attribute allowlist with
//! per-project opt-in, and secret-shape redaction for every free-text string.

/// Attribute keys schema v1 accepts by default. Each names operational metadata, never
/// content: no prompts, outputs, customer text, tokens or secrets.
pub const DEFAULT_ALLOWED_ATTRIBUTES: &[&str] = &[
    "business_key",
    "cache.hit",
    "content.kind",
    "content.length",
    "error.type",
    "http.method",
    "http.route",
    "http.status_code",
    "job.id",
    "job.runner",
    "provider",
    "provider.region",
    "queue.name",
    "retry.reason",
    "sampled",
    "tool.name",
    "validation.rule",
];

/// The replacement for anything secret-shaped.
pub const REDACTED: &str = "[redacted]";

/// How an attribute key is treated.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KeyTreatment {
    /// In the schema's default allowlist.
    Default,
    /// Allowed because the project opted in to this key (labeled in the console).
    OptIn,
    /// Withheld: neither key nor value is stored; the withholding is counted.
    Withheld,
}

/// A project's attribute policy.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Policy {
    pub opt_in_keys: Vec<String>,
}

impl Policy {
    pub fn treat(&self, key: &str) -> KeyTreatment {
        // A credential-named key is withheld whatever its value's shape and
        // whatever the caller opted in — opt-in can never whitelist a
        // credential (REDACTION-POLICY: the closed rule beats both lists).
        if credential_key(key.as_bytes()) {
            return KeyTreatment::Withheld;
        }
        if DEFAULT_ALLOWED_ATTRIBUTES.contains(&key) {
            KeyTreatment::Default
        } else if self.opt_in_keys.iter().any(|k| k == key) {
            KeyTreatment::OptIn
        } else {
            KeyTreatment::Withheld
        }
    }
}

/// Whether a key is in the default allowlist (the console labels the rest "opt-in").
pub fn is_default_attribute(key: &str) -> bool {
    DEFAULT_ALLOWED_ATTRIBUTES.contains(&key)
}

/// The treatment a field's text gets (`docs/REDACTION-POLICY.md`): the
/// role is a closed rule decided by the schema position, never by the
/// value's shape — the heuristics survive only on `FreeText`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FieldRole {
    /// Parsed to a closed format; the text never stores raw.
    Id,
    /// Parsed against a closed vocabulary.
    Enum,
    /// Numeric/bool — type-checked, never text.
    Scalar,
    /// RFC 3339 into `Timestamp`.
    Time,
    /// `opt_ident`'s closed refuse rules; stored verbatim otherwise —
    /// identifiers are never rewritten (`[redacted]` would corrupt what
    /// the caller reads back).
    Identifier,
    /// An attribute map: keys classified by `Policy::treat` (a
    /// credential-named key is always `Withheld`); stored string values
    /// then get the free-text backstop as defense in depth.
    KeyedValue,
    /// `redact()` — the heuristic backstop, the only heuristic role.
    FreeText,
}

/// Every logged or shown field → its role. Coverage is test-enforced:
/// a wire field with no row here is `field_not_allowed` at runtime AND
/// a red corpus test — a role is not optional paperwork
/// (`docs/REDACTION-POLICY.md`).
pub const FIELD_ROLES: &[(&str, FieldRole)] = &[
    ("event_id", FieldRole::Id),
    ("operation_id", FieldRole::Id),
    ("trace_id", FieldRole::Id),
    ("step_id", FieldRole::Id),
    ("parent_step_id", FieldRole::Id),
    ("source.instance_id", FieldRole::Id),
    ("seq", FieldRole::Scalar),
    ("op_seq", FieldRole::Scalar),
    ("attempt", FieldRole::Scalar),
    ("external_effect", FieldRole::Scalar),
    ("events_emitted", FieldRole::Scalar),
    ("dropped", FieldRole::Scalar),
    ("truncated", FieldRole::Scalar),
    ("usage", FieldRole::Scalar),
    ("cost_estimate", FieldRole::Scalar),
    ("cost_estimate.micros", FieldRole::Scalar),
    ("event_time", FieldRole::Time),
    ("first_dropped_at", FieldRole::Time),
    ("last_dropped_at", FieldRole::Time),
    ("event_type", FieldRole::Enum),
    ("kind", FieldRole::Enum),
    ("outcome", FieldRole::Enum),
    ("failure_class", FieldRole::Enum),
    ("uncertain_reason", FieldRole::Enum),
    ("reason", FieldRole::Enum),
    ("cost_estimate.currency", FieldRole::Enum),
    ("name", FieldRole::Identifier),
    ("release", FieldRole::Identifier),
    ("deployment", FieldRole::Identifier),
    ("request_id", FieldRole::Identifier),
    ("error_code", FieldRole::Identifier),
    ("model", FieldRole::Identifier),
    ("prompt_version", FieldRole::Identifier),
    ("config_version", FieldRole::Identifier),
    ("source.service", FieldRole::Identifier),
    ("source.sdk", FieldRole::Identifier),
    ("cost_estimate.basis", FieldRole::Identifier),
    ("attributes", FieldRole::KeyedValue),
    ("error_message", FieldRole::FreeText),
];

/// Prefixes of well-known credential formats; a token run after one is redacted.
const SECRET_PREFIXES: &[&str] = &[
    "aiops_ik_",
    "aiops_tk_",
    "sk-",
    "sk_live_",
    "sk_test_",
    "rk_live_",
    "ghp_",
    "gho_",
    "ghu_",
    "ghs_",
    "github_pat_",
    "glpat-",
    "xoxb-",
    "xoxp-",
    "xoxa-",
    "xoxs-",
    "AKIA",
    "ASIA",
    "hf_",
    "whsec_",
    "AIza",
    "SG.",
    "ya29.",
    "dop_v1_",
    "npm_",
    "pypi-",
    "sq0atp-",
    "sq0csp-",
    "shpat_",
    "shppa_",
    "shpca_",
    "shpss_",
    "GOCSPX-",
    "ghr_",
    "PMAK-",
    "sbp_",
    "glsa-",
    "gldt-",
    "glrt-",
    "nfp_",
    "lin_api_",
    "atlasv1.",
    "amzn.mws.",
    "dapi",
    "xapp-",
    "xoxe-",
    "dp.pt.",
    "dp.st.",
    "dp.ct.",
    "dp.audit.",
    "dp.scim.",
    "ntn_",
    "figd_",
];

/// Parts of a key name (split on `_`, `-`, `.`) that make its value a secret
/// (`access_token`, `X-Api-Key`, `db_password`, `Cookie`, …; review finding 12).
const SECRET_PARTS: &[&str] = &[
    "apikey",
    "auth",
    "authorization",
    "bearer",
    "cookie",
    "cred",
    "credential",
    "credentials",
    "creds",
    "jwt",
    "mfa",
    "otp",
    "pass",
    "passcode",
    "passphrase",
    "passwd",
    "password",
    "pin",
    "pwd",
    "secret",
    "sessid",
    "sig",
    "signature",
    "token",
];

/// Whole names that LOOK credential-shaped but are not (review round 6,
/// B1; round 7, N1/N6) — the closed safe list, matched on the name's
/// parts (`status_code`, `status-code`, `status.code` and `statusCode`
/// are the same name). This replaces the credential-word qualifier
/// lists: seven rounds of "which words make `code`/`key`/`pass` a
/// credential" each opened a new hole (`backup_code`, `security_code`,
/// `device_code`, `login_code`, `access_code`, `oauth_code`,
/// `one_time_code`, `2fa_code` slipped the seven-name qualifier list —
/// N1), so the keep is now the CLOSED side. A `code`, `key` or `pass`
/// name not listed here is a credential. Entries are justified in
/// `docs/REDACTION-POLICY.md`.
const NON_CREDENTIAL_NAMES: &[&[&str]] = &[
    // `code` names that are operational identifiers, never credentials —
    // `status_code:404`, `zip_code:90210`, an exit code. Any other
    // `*code` is a credential (`backup_code`, `verification.code`, …).
    &["status", "code"],
    &["http", "status", "code"],
    &["error", "code"],
    &["exit", "code"],
    &["reason", "code"],
    &["result", "code"],
    &["zip", "code"],
    &["area", "code"],
    &["postal", "code"],
    &["country", "code"],
    &["currency", "code"],
    &["iso", "code"],
    // Data-model and transport `*key` names (B1/N6): the project's own
    // declared identifiers plus the real-world OTel names the review
    // named — a Kafka record key and an S3 object key are content
    // references, not secrets.
    &["business", "key"],
    &["cache", "key"],
    &["foreign", "key"],
    &["idempotency", "key"],
    &["partition", "key"],
    &["primary", "key"],
    &["public", "key"],
    &["sort", "key"],
    &["aws", "s3", "key"],
    &["messaging", "kafka", "message", "key"],
    // `*pass` words that are not credentials (N6): `bypass` and
    // `compass` end in `pass` and name no secret.
    &["bypass"],
    &["compass"],
];

/// The `name` of a `name<sep>value` segment in free text keeps its value
/// ONLY under a name on the benign list (review round 7, N1) — every
/// other name loses its value, whatever the value's shape. Multi-word
/// names come from the `NON_CREDENTIAL` namespace (a declared non-credential
/// name is benign in text too — except bare `code`, whose free-text value
/// is too ambiguous to keep); these are the single-word additions, the
/// operational vocabulary an error message legitimately carries. Each is
/// justified in `docs/REDACTION-POLICY.md`. No `JOINABLE_TAILS` word is
/// benign ALONE (review round 8, N8/N11): `key`, `id`, `name` as whole
/// names are exactly the shapes a credential wears — `?key=X`, `session
/// id=X`, `client name: X` — their keeps live in the two-part entries
/// (`cache key`, `public key`).
const BENIGN_WORDS: &[&str] = &[
    "attempt", "count", "duration", "error", "host", "job", "message", "method", "path", "port",
    "reason", "retry", "route", "sha256", "state", "status", "timeout", "url", "user",
];

/// Multi-word benign names that are not credential-shaped at all — the
/// `NON_CREDENTIAL` list covers the credential-looking ones.
const BENIGN_TEXT_NAMES: &[&[&str]] = &[&["duration", "ms"]];

/// URL schemes — a scheme's `:` never opens a `name:value` pair
/// (`https://h.io` is a URL, not a value; review round 7, N1). Only the
/// schemes operators' messages actually carry are listed, and a scheme
/// exempts ONLY before `://` — `access_token://0_aa` is a credential in
/// scheme's clothing, so `https: foo` still loses its value.
const SCHEMES: &[&str] = &[
    "amqp", "ftp", "grpc", "http", "https", "mongodb", "mysql", "postgres", "redis", "ssh", "ws",
    "wss",
];

/// A key name's parts, lowercased: split on `_`, `-`, `.` and at camelCase humps
/// (`accessToken` → `access`, `token`; review N5).
fn key_parts(key: &[u8]) -> Vec<Vec<u8>> {
    let mut parts = vec![Vec::new()];
    for (n, &b) in key.iter().enumerate() {
        if matches!(b, b'_' | b'-' | b'.') {
            parts.push(Vec::new());
            continue;
        }
        let hump = b.is_ascii_uppercase() && n > 0 && key[n - 1].is_ascii_lowercase();
        if hump {
            parts.push(Vec::new());
        }
        if let Some(last) = parts.last_mut() {
            last.push(b.to_ascii_lowercase());
        }
    }
    parts
}

/// A key part ending in a credential word names a secret: `PGPASSWORD`,
/// `PGPASS`, `passwordhash`, `accessToken`, `ASP.NET_SessionId`,
/// `connect.sid`, `laravel_session` (review S1-2, round 6 B1).
/// Suffix, not substring: `tokens`, `secretary` and `sessionless` stay readable.
const SECRET_SUFFIXES: &[&[u8]] = &[
    b"mfa",
    b"otp",
    b"pass",
    b"passcode",
    b"passwd",
    b"password",
    b"passwordhash",
    b"pin",
    b"pwd",
    b"secret",
    b"session",
    b"sessionid",
    b"sessid",
    b"sid",
    b"token",
];

/// Whether the name's non-empty parts equal `entry` exactly.
fn name_on(parts: &[Vec<u8>], entry: &[&str]) -> bool {
    let parts: Vec<&[u8]> = parts
        .iter()
        .filter(|p| !p.is_empty())
        .map(Vec::as_slice)
        .collect();
    parts.len() == entry.len() && parts.iter().zip(entry).all(|(p, e)| *p == e.as_bytes())
}

/// The `CREDENTIAL_KEYS` namespace (`docs/REDACTION-POLICY.md`): whether a key
/// name — in a wire attribute map, an identifier's `name:value`, or keyed text
/// inside free text — names a credential. A credential-named key's value dies
/// whatever its shape; the name alone decides.
pub fn credential_key(key: &[u8]) -> bool {
    let parts = key_parts(key);
    let parts: Vec<Vec<u8>> = parts.into_iter().filter(|p| !p.is_empty()).collect();
    // The whole name decides first: a closed set of names that look
    // credential-shaped but are not — the safe list beats every rule
    // below (review round 7, N1/N6 — `status_code`, `aws.s3.key`,
    // `bypass`, `compass` keep; `backup_code` still dies).
    if NON_CREDENTIAL_NAMES.iter().any(|e| name_on(&parts, e)) {
        return false;
    }
    // `…status_code` and `…exit.code` are operational at any namespace
    // depth — `http.response.status_code`, `rpc.grpc.status_code`,
    // `db.response.status_code`, `process.exit.code` are the OTel names
    // real emitters use (round 8, N13). The trailing rule is exactly
    // these two tails: `verification.code`, `backup.code` and every
    // other `*code` still die.
    let tail = |a: &[u8], b: &[u8]| {
        parts.len() >= 2 && parts[parts.len() - 2] == a && parts[parts.len() - 1] == b
    };
    if tail(b"status", b"code") || tail(b"exit", b"code") {
        return false;
    }
    for part in &parts {
        if SECRET_PARTS.iter().any(|s| s.as_bytes() == part.as_slice())
            || SECRET_SUFFIXES.iter().any(|s| part.ends_with(s))
        {
            return true;
        }
        // `code` with siblings names a credential unless the whole name
        // was declared safe above — `backup_code`, `security_code`,
        // `oauth_code` die where a seven-name qualifier list kept
        // admitting a new spelling (review round 7, N1). Bare `code`
        // stays an identifier: `code:ab12cd`.
        if part.as_slice() == b"code" && parts.len() > 1 {
            return true;
        }
    }
    // ANY part ending in `key` names a credential — `stripe_key`,
    // `hmac_key`, `privatekey`, `OpenAIApiKey`, `X-Api-Key`, `accesskey`
    // (review round 6, B1). A part that is exactly `key` only counts
    // with siblings: `key=article:42` is operational text, `x-api-key`
    // is not.
    parts
        .iter()
        .any(|p| p.ends_with(b"key") && (p.len() > 3 || parts.len() > 1))
}

fn is_key_byte(b: u8) -> bool {
    b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-' | b'.')
}

/// Schemes whose credential follows them (`Bearer abc…`).
const AUTH_SCHEMES: &[&str] = &["bearer ", "basic "];

const MIN_SECRET_RUN: usize = 8;
/// Percent-decoding passes at most — `%25` nests an escape inside an escape,
/// and each pass only shrinks the text.
const DECODE_PASSES: usize = 4;

fn is_word(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_'
}

fn token_run(bytes: &[u8], extra: &[u8]) -> usize {
    bytes
        .iter()
        .take_while(|b| b.is_ascii_alphanumeric() || extra.contains(b))
        .count()
}

fn starts_with_ignore_case(hay: &[u8], needle: &str) -> bool {
    hay.len() >= needle.len() && hay[..needle.len()].eq_ignore_ascii_case(needle.as_bytes())
}

/// Each decoded byte's `(offset, len)` in the raw text.
type RawMap = Vec<(usize, usize)>;

/// Percent-decoded view of `bytes`, plus each decoded byte's `(offset, len)`
/// in the raw text (`%XX` decodes to one byte spanning three). `None` when
/// there is nothing to decode — the common case allocates nothing.
fn percent_decode(bytes: &[u8]) -> Option<(Vec<u8>, RawMap)> {
    if !bytes.contains(&b'%') {
        return None;
    }
    let mut decoded = Vec::with_capacity(bytes.len());
    let mut raw = Vec::with_capacity(bytes.len());
    let mut changed = false;
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%'
            && let (Some(a), Some(b)) = (bytes.get(i + 1), bytes.get(i + 2))
            && a.is_ascii_hexdigit()
            && b.is_ascii_hexdigit()
        {
            decoded.push(hex_val(*a) << 4 | hex_val(*b));
            raw.push((i, 3));
            i += 3;
            changed = true;
        } else {
            decoded.push(bytes[i]);
            raw.push((i, 1));
            i += 1;
        }
    }
    changed.then_some((decoded, raw))
}

fn hex_val(b: u8) -> u8 {
    match b {
        b'0'..=b'9' => b - b'0',
        b'a'..=b'f' => b - b'a' + 10,
        _ => b - b'A' + 10,
    }
}

/// Escape forms the decoder cannot plainly read (review round 7, N2):
/// `%XX` percent-decoding is the ONLY supported escape. `%u` (`%u003A`),
/// numeric HTML entities (`&#61;`, `&#x3a;`), named entities (`&colon;`)
/// and `\x`/`\u` byte escapes hide keys and separators the way a nested
/// `%25` does — `secret_value` finds no `:` in `password\x3ahunter2`
/// and the credential stores verbatim. Like the capped-decode residual,
/// the answer is to kill the field whole: an unreadable encoding can
/// hide anything, so nothing in the field survives.
fn undecodable_escape(bytes: &[u8]) -> bool {
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            // A NUL is a control byte, not text — it can sit inside a key
            // or separator and hide the boundary the parser never sees.
            0 => return true,
            b'%' => {
                if matches!(bytes.get(i + 1), Some(b'u' | b'U')) {
                    return true;
                }
                i += 1;
            }
            b'\\' => {
                // `\x`, `\u`, `\U` byte escapes; `\`+digit octal (`\072`),
                // `\`+hex CSS escapes (`\3a`), `\N{…}` named escapes
                // (round 8, N10). `\n`, `\:`, `\\` and the rest stay
                // plain text — they decode to bytes the parser already
                // reads literally.
                if matches!(bytes.get(i + 1), Some(b'x' | b'X' | b'u' | b'U'))
                    || bytes.get(i + 1).is_some_and(u8::is_ascii_hexdigit)
                    || bytes[i + 1..].starts_with(b"N{")
                {
                    return true;
                }
                i += 1;
            }
            b'&' => {
                // `&#…;` numeric/hex entities — `&#` is never plain text.
                if bytes.get(i + 1) == Some(&b'#') {
                    return true;
                }
                // `&name;` named entities: letters only, bounded like the
                // real vocabulary (`&colon;`, `&amp;`). An unclosed `&`
                // or a non-letter run is literal text and keeps.
                let name = bytes[i + 1..]
                    .iter()
                    .take(16)
                    .take_while(|b| b.is_ascii_alphabetic())
                    .count();
                if name > 0 && bytes.get(i + 1 + name) == Some(&b';') {
                    return true;
                }
                i += 1;
            }
            _ => i += 1,
        }
    }
    false
}

/// The `(start, end)` spans of every secret shape in `view` — one scan.
fn secret_spans(view: &[u8]) -> Vec<(usize, usize)> {
    let mut spans = Vec::new();
    let mut i = 0;
    while i < view.len() {
        if let Some((keep, end)) = match_secret(view, i) {
            spans.push((i + keep, end));
            // A userinfo match ends at `@` with `://` inside its kept
            // prefix — the user part rode the "keep the user" rule unscanned.
            // Rescan from just after the `://`: a credential in the user
            // slot (`ghp_…:x-oauth-basic@` is how real tokens travel) must
            // die. Every other shape skips past its end; the merge absorbs
            // the overlap with the password span (review N1 residual).
            let user = (view.get(end) == Some(&b'@'))
                .then(|| view[i..i + keep].windows(3).position(|w| w == b"://"))
                .flatten();
            i = match user {
                Some(p) => i + p + 3,
                None => end,
            };
            continue;
        }
        i += 1;
        // A position after a word byte can start no shape — every family
        // requires its own boundary — so one pass skips them all. Without
        // it, every byte of a long token run re-runs the run analysis and
        // the scan goes quadratic on `aaaa…`-style inputs (review N-J).
        // Three exceptions still get checked: a `:` (userinfo needs no
        // boundary — `https` ends in a letter), positions after
        // `-`/`+`/`/`/`=` (an interior `ghp_`, a `password:` after `=`),
        // and the position after a leading `_` — `match_secret`'s own
        // boundary rule: `_` opening a token (`_AKIA…_` in Markdown
        // italics) is a boundary, `_` joining two words is not (review
        // round 5, finding 1 — the skip must mirror it or that branch
        // can never run).
        while i < view.len()
            && is_word(view[i - 1])
            && view[i] != b':'
            && !(view[i - 1] == b'_' && (i < 2 || !is_word(view[i - 2])))
        {
            i += 1;
        }
    }
    // The user-part rescan can push a span that starts BEFORE one already
    // pushed — the merge below walks forward only, so an unordered span is
    // absorbed and silently lost. Sort so every span is emitted.
    spans.sort_unstable();
    spans
}

/// Replaces secret-shaped substrings with [`REDACTED`]. Returns `None` when nothing
/// matched (the common case allocates nothing). Linear in the input for a fixed pattern
/// set; inputs are already capped (≤ 512 bytes).
///
/// This is the free-text backstop — `FieldRole::FreeText` in
/// `docs/REDACTION-POLICY.md`. It decides nothing under a credential *key*:
/// `treat()` withholds those by name before a value ever reaches a scanner.
pub fn redact(text: &str) -> Option<String> {
    let bytes = text.as_bytes();
    // An escape form the decoder cannot plainly read kills the WHOLE
    // field before any span work (review round 7, N2): `%u`, `\x`,
    // `\u`, `&#…;` and `&name;` hide keys and separators exactly the
    // way the `%25` residual does, and fail-closed is the only honest
    // answer to an unreadable encoding.
    if undecodable_escape(bytes) {
        return Some(REDACTED.to_owned());
    }
    let mut spans = secret_spans(bytes);
    // Percent-encoded text hides keys and separators from the raw scanner
    // (review N7): `%63%6C…` is `client…`, `%3A` the `:`. An escape can also
    // FAKE a byte — `%0C` reads as a form feed but is three plain bytes — so
    // the decoded view is scanned in ADDITION and its matches mapped back
    // onto raw spans; it never replaces the raw scan. `%25` decodes to `%`,
    // so one pass leaves `%3A` literal — the scan repeats until the view is
    // stable, bounded by DECODE_PASSES (review residual; each pass only
    // shrinks the text).
    if bytes.contains(&b'%') {
        // `view` is the current decoding; `map` tracks each view byte's
        // (offset, len) in the RAW text — the identity to start.
        let mut view = bytes.to_vec();
        let mut map: Vec<(usize, usize)> = (0..view.len()).map(|i| (i, 1)).collect();
        for _ in 0..DECODE_PASSES {
            let Some((decoded, m)) = percent_decode(&view) else {
                break;
            };
            // A pass can decode INTO an unsupported escape form — `%2575`
            // yields `%u`, `%5C` a `\` — so every view gets the same
            // fail-closed check the raw text did (review round 7, N2).
            if undecodable_escape(&decoded) {
                return Some(REDACTED.to_owned());
            }
            // Bytes that are not valid UTF-8 — overlong encodings like
            // `%C0%BA` (`:`) — hide separators the scanners never parse;
            // the field dies whole (round 8, N10).
            if std::str::from_utf8(&decoded).is_err() {
                return Some(REDACTED.to_owned());
            }
            // Compose the maps: decoded byte j spans view bytes o..o+len —
            // unwind through `map` to the raw extent covering them all.
            let composed: Vec<(usize, usize)> = m
                .iter()
                .map(|&(o, len)| {
                    let start = map[o].0;
                    (start, map[o + len - 1].0 + map[o + len - 1].1 - start)
                })
                .collect();
            for (start, end) in secret_spans(&decoded) {
                spans.push((composed[start].0, composed[end - 1].0 + composed[end - 1].1));
            }
            view = decoded;
            map = composed;
        }
        // The pass cap ran out with decodable text left: a `%25`-nested
        // escape deeper than DECODE_PASSES still hides its key — and the
        // hidden byte can be the key's own separator, so the text BESIDE a
        // residual span is where the credential sits
        // (`password%252525253Ahunter2` → span-level work stored
        // `password[redacted]hunter2`; review round 6, A1). Fail closed on
        // the WHOLE field: KEYED_REDACT is 100% by construction only
        // because nothing survives an unreadable key.
        if percent_decode(&view).is_some() {
            return Some(REDACTED.to_owned());
        }
        spans.sort_unstable();
        spans.dedup();
    }
    // Merge overlapping spans — a secret found on both views maps to the same
    // raw bytes — and emit one redaction each. Every span boundary is ASCII.
    let mut spans = spans.into_iter();
    let mut cur = spans.next()?;
    let mut out = String::with_capacity(text.len());
    let mut copied = 0;
    for span in spans {
        if span.0 <= cur.1 {
            cur.1 = cur.1.max(span.1);
        } else {
            out.push_str(&text[copied..cur.0]);
            out.push_str(REDACTED);
            copied = cur.1;
            cur = span;
        }
    }
    out.push_str(&text[copied..cur.0]);
    out.push_str(REDACTED);
    out.push_str(&text[cur.1..]);
    Some(out)
}

/// URL userinfo: `scheme://user:password@host` keeps the user and hides the password.
/// The password may itself contain `/ ? #` (review S1-2), so the userinfo runs to
/// whitespace, not the first path delimiter; the LAST `@` still separates it from the
/// host.
fn url_password(bytes: &[u8], i: usize) -> Option<(usize, usize)> {
    let rest = &bytes[i..];
    if !rest.starts_with(b"://") {
        return None;
    }
    let seg = rest[3..]
        .iter()
        .take_while(|b| !b.is_ascii_whitespace())
        .count();
    let userinfo = &rest[3..3 + seg];
    let at = userinfo.iter().rposition(|b| *b == b'@')?;
    let colon = userinfo[..at].iter().position(|b| *b == b':')?;
    // The user part is kept verbatim, so it must LOOK like userinfo: a path,
    // query or quote byte in it means this '@' belongs to something else (an
    // email inside minified JSON — review N1) — decline so the keyed-secret
    // pass scans the text instead.
    if userinfo[..colon]
        .iter()
        .any(|b| matches!(b, b'/' | b'?' | b'#' | b'"' | b'\''))
    {
        return None;
    }
    (colon + 1 < at).then_some((3 + colon + 1, i + 3 + at))
}

/// Quote, escape and padding bytes allowed around a key and its value
/// (`"key"`, `\"key\"`, `key\t=\t…`, `key:\n…`). Tab, CR and LF pad a
/// separator like a space does — a newline between `password:` and its
/// value hides nothing (round 8, N10). Closing `)`/`]`/`}` pad too —
/// a name wrapped in brackets still names a credential: `(key): x`,
/// `[token] = y` (review round 8, probe t4).
fn is_quoting(b: u8) -> bool {
    matches!(
        b,
        b' ' | b'\t' | b'\r' | b'\n' | b'"' | b'\'' | b'\\' | b')' | b']' | b'}'
    )
}

/// A secret's value that starts a JSON container: to the matching close
/// (brackets inside quoted strings don't count, and `{`/`[` nest together);
/// unclosed runs to the line's end — hiding too much is safer than leaving
/// the tail (reviews S1-2, N7). The caller guarantees `{` or `[` at byte 0.
fn json_container_len(value: &[u8]) -> usize {
    let mut depth = 0usize;
    let mut in_string = false;
    let mut k = 0;
    while k < value.len() {
        let b = value[k];
        if in_string {
            if b == b'\\' {
                k += 1;
            } else if b == b'"' {
                in_string = false;
            }
        } else if b == b'"' {
            in_string = true;
        } else if b == b'{' || b == b'[' {
            depth += 1;
        } else if b == b'}' || b == b']' {
            depth -= 1;
            if depth == 0 {
                return k + 1;
            }
        } else if b == b'\r' || b == b'\n' {
            break;
        }
        k += 1;
    }
    // A string ending in a backslash pushes k one past the end; never report a
    // length the caller can't slice (review N2).
    k.min(value.len())
}

/// After a secret key, the separator and value: `(bytes to keep, end of the value)`, both
/// relative to `after`. Separators: `=`, `:`, `=>` (Ruby), `%3D` (URL-encoded), each with
/// optional spaces, quotes and escapes around it. A quoted value runs to its closing quote;
/// an `Authorization` or `Cookie` header's value is the rest of its line — `;`-joined
/// pairs are all credential (reviews N5, S1-2) — and a `{` starts a JSON object.
fn secret_value(key: &[u8], after: &[u8]) -> Option<(usize, usize)> {
    let mut j = after.iter().take_while(|b| is_quoting(**b)).count();
    let sep = if after[j..].starts_with(b"=>") {
        2
    } else if after.get(j).is_some_and(|b| *b == b'=' || *b == b':') {
        1
    } else if starts_with_ignore_case(&after[j..], "%3d") {
        3
    } else if after[j..].starts_with("：".as_bytes()) || after[j..].starts_with("＝".as_bytes()) {
        // Fullwidth `：`/`＝` separate like their ASCII forms — a
        // copy-pasted `password：hunter2` is still a keyed credential
        // (round 8, N10).
        3
    } else {
        return None;
    };
    j += sep;
    let opening = after[j..].iter().take_while(|b| is_quoting(**b)).count();
    let run = &after[j..j + opening];
    let qpos = run.iter().rposition(|b| *b == b'"' || *b == b'\'');
    let quote = qpos.map(|p| run[p]);
    // `\"key\":\"value\"` — an escaped opening quote means the value's own
    // delimiter is `\"` too, so a backslash inside can only open the close.
    let quote_escaped = qpos.is_some_and(|p| p > 0 && run[p - 1] == b'\\');
    j += opening;
    let value = &after[j..];
    let last_part = key_parts(key).pop().unwrap_or_default();
    // The normal extent: a quoted value runs to its closing quote; an unquoted
    // one stops only at whitespace, a quote or `&` — `,` and `;` are part of a
    // credential, not separators (review N7c). Inside a real quote a `\x`
    // pair belongs to the value — `Zq8\"kLm` keeps going past the escape;
    // only an unescaped `q` ends it (review R3).
    let normal = if let Some(q) = quote {
        if quote_escaped {
            // The value's own delimiter is `\"`: a single backslash plus
            // the quote closes it, while a backslash RUN of two or more
            // is inner content — `\\` a literal backslash, `\\\"` that
            // plus an escaped quote — and any other `\x` pair is an
            // escape that belongs to the value. Stopping at the first
            // `\` leaked everything after it (review N-D).
            let mut n = 0;
            while n < value.len() {
                match value[n] {
                    b'\r' | b'\n' => break,
                    b'\\' => {
                        let run = value[n..].iter().take_while(|b| **b == b'\\').count();
                        if run >= 2 {
                            n += run;
                            if value.get(n) == Some(&q) {
                                n += 1;
                            }
                        } else if value.get(n + 1) == Some(&q) {
                            break;
                        } else {
                            n += (n + 2).min(value.len()) - n;
                        }
                    }
                    b if b == q => break,
                    _ => n += 1,
                }
            }
            n
        } else {
            let mut n = 0;
            while n < value.len() {
                match value[n] {
                    b'\\' if n + 1 < value.len() => n += 2,
                    b'\r' | b'\n' => break,
                    b if b == q => break,
                    _ => n += 1,
                }
            }
            n
        }
    } else {
        // `Bearer <token>`: the value is the scheme and its token.
        let scheme = AUTH_SCHEMES
            .iter()
            .find(|s| starts_with_ignore_case(value, s))
            .map_or(0, |s| s.len());
        // An unquoted value ends at whitespace ONLY — `&`, `;`, quotes
        // and `,` are all inside a credential (`password=hunter&2xyz`
        // keeps nothing; round 8). The same rule bounds a `Bearer`
        // token run.
        scheme
            + value[scheme..]
                .iter()
                .take_while(|b| !b.is_ascii_whitespace())
                .count()
    };
    let len = if last_part == b"authorization" || last_part == b"cookie" {
        value.iter().take_while(|b| !b"\r\n".contains(b)).count()
    } else if value.first() == Some(&b'{') || value.first() == Some(&b'[') {
        // A container can close early while the credential runs on —
        // `"[ab]hunter2"`: the value reaches the farther of the two (NF2).
        json_container_len(value).max(normal)
    } else {
        normal
    };
    (len > 0).then_some((j, j + len))
}

/// The credential shapes an identifier is refused on (review N3): PEM
/// material, known token prefixes, bearer/basic headers and JWTs. The
/// free-text heuristics below (`key=`-style names, long mixed runs) stay
/// out — real model ids and namespaced codes are not secrets.
fn high_confidence(bytes: &[u8], i: usize) -> Option<(usize, usize)> {
    let rest = &bytes[i..];
    if rest.starts_with(b"-----BEGIN") {
        return Some((0, bytes.len()));
    }
    for prefix in SECRET_PREFIXES {
        if rest.starts_with(prefix.as_bytes()) {
            // `.` is in the run: SendGrid/Doppler/JWT-shaped keys dot their segments.
            let run = token_run(&rest[prefix.len()..], b"_-.");
            if run >= MIN_SECRET_RUN {
                return Some((0, i + prefix.len() + run));
            }
        }
    }
    for scheme in AUTH_SCHEMES {
        if starts_with_ignore_case(rest, scheme) {
            let run = token_run(&rest[scheme.len()..], b"_-+/=.~");
            if run >= MIN_SECRET_RUN {
                return Some((scheme.len(), i + scheme.len() + run));
            }
        }
    }
    if rest.starts_with(b"eyJ") {
        let run = token_run(rest, b"_-.");
        let dots = rest[..run].split(|b| *b == b'.').count() - 1;
        // A whole JWT (header.payload.sig) or a piece still ≥30 — a split
        // line can cut the dots off a long `eyJ` run (review N7).
        if (run >= 20 && dots >= 2) || run >= 30 {
            return Some((0, i + run));
        }
    }
    None
}

/// `:`-tail pieces under a credential key that ARE identifier text —
/// event states and ports, never credential values (review N-E).
const STATE_WORDS: &[&[u8]] = &[
    b"created", b"denied", b"expired", b"failed", b"login", b"logout", b"ok", b"pending",
    b"refused", b"revoked", b"started", b"timeout",
];

/// Whether `text` holds a high-confidence credential shape — the declared
/// identifier rule-set, `FieldRole::Identifier` in `docs/REDACTION-POLICY.md`.
/// [`crate::validate`] runs on identifier fields
/// (model ids, release names, request ids). A model id is a long mixed run
/// and `auth:login` a key-looking pair; neither is a credential, so only
/// these shapes refuse (review N3).
/// A `key:value` pair whose key names a secret refuses too — `password:x` is
/// not an identifier (review N3 residual). The `:`-tail keep is narrow: a
/// tail of state words (`token:expired` is an event), or ONE port-shaped
/// digit piece under a key whose last part is not itself a credential
/// (`session-api:8080` is a port; `password:4821` and `password:1234-5678`
/// are PINs, `auth:hunter2` a credential — `auth`/`authorization` carry no
/// exemption, review round 5). Everything else — `password:hunter2`,
/// `password:123456`, `token:<32 hex>` — refuses.
/// A bare ≥32 lowercase-hex field is a credential shape in EVERY
/// identifier field except the two declared to carry hex — `release`
/// (commit SHA) and `request_id` (hex trace id). A Twilio auth token or a
/// Datadog API key wears exactly this shape; in `deployment`, `model`,
/// `error_code`, `source.*`, `cost_estimate.basis` it refuses (review
/// round 6, A4).
pub fn looks_like_secret(text: &str, field: &str) -> bool {
    /// The only fields declared to carry bare hex (round 6, A4).
    const BARE_HEX_KEPT: &[&str] = &["release", "request_id"];
    let bytes = text.as_bytes();
    if bytes.len() >= 32
        && !BARE_HEX_KEPT.contains(&field)
        && bytes
            .iter()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(b))
    {
        return true;
    }
    (0..bytes.len()).any(|i| {
        if url_password(bytes, i).is_some()
            || ((i == 0 || !is_word(bytes[i - 1])) && high_confidence(bytes, i).is_some())
        {
            return true;
        }
        // `name:value` / `name=value` where the name names a credential.
        if i > 0 && is_key_byte(bytes[i - 1]) {
            return false;
        }
        let rest = &bytes[i..];
        // The WHOLE name is measured (round 8, N9): the input is at most
        // 512 bytes, so a cap cannot hide a separator — a 72-byte dotted
        // name still ends at its own `=`. The separator check also takes
        // the fullwidth forms a copy-paste can carry.
        let key_len = rest.iter().take_while(|b| is_key_byte(**b)).count();
        let sep_len = if rest[key_len..].starts_with("：".as_bytes())
            || rest[key_len..].starts_with("＝".as_bytes())
        {
            3
        } else {
            usize::from(
                rest[key_len..]
                    .first()
                    .is_some_and(|b| matches!(b, b'=' | b':')),
            )
        };
        if key_len == 0 || sep_len == 0 {
            return false;
        }
        let key = &rest[..key_len];
        if !credential_key(key) {
            return false;
        }
        if rest[key_len] == b'=' {
            return true;
        }
        // A credential key's `:`-tail keeps ONLY: a tail made entirely of
        // state words (`token:expired` is an event), or ONE all-digit
        // piece under six digits when the key's LAST part is not itself a
        // credential (`session-api:8080` is a port — `session` is a
        // credential, `api` is not). Anything else refuses: `pin`/`otp`/
        // `passcode`/`mfa` and qualified-`code` keys, `auth:`-keyed
        // credentials, and digit runs a credential key makes a PIN —
        // `password:4821`, `password:1234-5678`, `token:12345` are
        // credentials wearing a port's shape (review round 5, finding 5).
        let tail = &rest[key_len + 1..];
        let parts = key_parts(key);
        // `code` is credential-shaped here whenever the whole name is not
        // on the closed safe list — `reset.code:4421` is a PIN wearing a
        // port's shape, not a service name; `status_code:404` keeps
        // (review round 6, A3 follow-up; round 7, N1).
        let last_is_credential = parts.last().is_some_and(|p| {
            credential_key(p)
                || (p.as_slice() == b"code"
                    && parts.len() > 1
                    && !NON_CREDENTIAL_NAMES.iter().any(|e| name_on(&parts, e)))
        });
        let state_tail = tail
            .split(|b| matches!(b, b':' | b'.' | b'-' | b'_' | b'/'))
            .all(|p| STATE_WORDS.contains(&p));
        let port_tail = !last_is_credential
            && !tail.is_empty()
            && tail.len() <= 5
            && tail.iter().all(u8::is_ascii_digit);
        !(state_tail || port_tail)
    })
}

/// Words join a free-text name only when it ends in one of these parts —
/// the terminals the benign list's multi-word entries use (`status
/// code`, `cache key`, `duration ms`) and the identifier words a
/// credential name would wear (`session id`, `user name`). Under the
/// rule a joined name is checked WHOLE against the closed lists, so a
/// join can only ever take a keep away: `image sha256` and `worker
/// --job` keep their single-word names, `verification code` and
/// `secret key` become names that die (review round 7, N1).
const JOINABLE_TAILS: &[&str] = &["code", "id", "key", "ms", "name"];

/// The name of a `name<sep>value` segment, as parts: the run's own parts
/// plus, when its last part is joinable, up to two words reached LEFT
/// across whitespace (`verification code`, `one time code`). Three is
/// the bound because the benign list's spaced entries are two parts; a
/// longer run can only fail the list anyway. A flag's `--` is
/// punctuation — it contributes no parts and separates the name from
/// the word before it.
fn segment_name(bytes: &[u8], key_start: usize, key_len: usize) -> Vec<Vec<u8>> {
    let run_end = key_start + key_len;
    let mut parts: Vec<Vec<u8>> = key_parts(&bytes[key_start..run_end])
        .into_iter()
        .filter(|p| !p.is_empty())
        .collect();
    if parts
        .last()
        .is_some_and(|p| JOINABLE_TAILS.iter().any(|t| p.as_slice() == t.as_bytes()))
    {
        let mut left = key_start;
        let mut joined: Vec<Vec<u8>> = Vec::new();
        for _ in 0..2 {
            // The word before `left`, if it reaches `left` through whitespace.
            let mut j = left;
            while j > 0 && bytes[j - 1].is_ascii_whitespace() {
                j -= 1;
            }
            let end = j;
            while j > 0 && is_key_byte(bytes[j - 1]) {
                j -= 1;
            }
            // A reached word with no letter is punctuation (`--`), not a
            // name part — it separates, so nothing beyond it joins either.
            if j == end || !bytes[j..end].iter().any(u8::is_ascii_alphanumeric) {
                break;
            }
            // A word that sits as a `name<sep>` VALUE cannot be a name —
            // `status: degraded error_code:` keeps `degraded` out of
            // `error_code`'s name (round 7: the join must never steal a
            // value; every earlier segment dies whole on its own name).
            let mut k = j;
            while k > 0 && bytes[k - 1].is_ascii_whitespace() {
                k -= 1;
            }
            if k > 0 && matches!(bytes[k - 1], b':' | b'=') {
                break;
            }
            joined.extend(
                key_parts(&bytes[j..end])
                    .into_iter()
                    .filter(|p| !p.is_empty()),
            );
            left = j;
        }
        joined.reverse();
        joined.extend(parts);
        parts = joined;
    }
    parts
}

/// Whether a free-text `name<sep>value` segment's name is on the closed
/// benign list (review round 7, N1): a single word from `BENIGN_WORDS`,
/// or a multi-word name from `NON_CREDENTIAL_NAMES` (a declared
/// non-credential name is benign in text too — bare `code` excepted:
/// `code: 482913` is too ambiguous to keep) or `BENIGN_TEXT_NAMES`.
fn benign_text_name(run: &[Vec<u8>], joined: &[Vec<u8>]) -> bool {
    if joined.len() == 1 {
        return BENIGN_WORDS.iter().any(|w| joined[0] == w.as_bytes());
    }
    // The same trailing-parts rule `credential_key` applies (round 8,
    // N13): `…status.code`/`…exit.code` are operational at any depth —
    // `rpc.grpc.status_code: 0` keeps like `http.status_code` does. The
    // rule reads the RUN's own parts: a space-joined `the status code`
    // is words, not a namespace, and still dies (round 7, N1).
    let tail =
        |a: &[u8], b: &[u8]| run.len() >= 2 && run[run.len() - 2] == a && run[run.len() - 1] == b;
    tail(b"status", b"code")
        || tail(b"exit", b"code")
        || NON_CREDENTIAL_NAMES
            .iter()
            .chain(BENIGN_TEXT_NAMES)
            .any(|e| name_on(joined, e))
}

/// The segment's last part is a URL scheme — `dial redis://…` still
/// reads `redis:` as a scheme even though `dial` joined the name.
/// Exempt only when `://` follows it (the caller checks), so
/// `access_token://0_aa` and `https: foo` still lose the value.
fn scheme_name(parts: &[Vec<u8>]) -> bool {
    parts
        .last()
        .is_some_and(|p| SCHEMES.iter().any(|s| p.as_slice() == s.as_bytes()))
}

/// At `i`, returns `(bytes to keep before the redaction, end of the secret)`.
fn match_secret(bytes: &[u8], i: usize) -> Option<(usize, usize)> {
    let rest = &bytes[i..];
    // URL userinfo follows the scheme's letters, so it needs no word boundary.
    if let Some(found) = url_password(bytes, i) {
        return Some(found);
    }
    // Every other shape starts a word — except after a leading `_`: a
    // base64url token may open with one (`_AaA…`), and `_` joining two
    // words is still no boundary (`api_key`).
    if i > 0 && is_word(bytes[i - 1]) {
        let leading_underscore = bytes[i - 1] == b'_' && (i < 2 || !is_word(bytes[i - 2]));
        if !leading_underscore {
            return None;
        }
    }
    if let Some(found) = high_confidence(bytes, i) {
        return Some(found);
    }
    // `key=value` / `key: value` where the key names a secret. The key must start here
    // (the caller checked the word boundary; a key byte before it would make it a suffix).
    // `name<sep>value` — the keep is an ALLOWLIST (review round 7, N1):
    // a segment keeps its value only under a name on the closed benign
    // list; every other name loses it, whatever the value's shape. The
    // name is up to three space-separated words ending at the separator —
    // `verification code` is one name and so is `status code` (a benign
    // entry), but `the status code` is a different name and loses its
    // value like anything unlisted.
    if i == 0 || !is_key_byte(bytes[i - 1]) {
        // The WHOLE name is measured (round 8, N9): input is at most 512
        // bytes, so a cap cannot hide a separator — a 72-byte dotted
        // name still ends at its own `=` and its value still dies.
        let key_len = rest.iter().take_while(|b| is_key_byte(**b)).count();
        if key_len > 0 {
            let run_parts: Vec<Vec<u8>> = key_parts(&rest[..key_len])
                .into_iter()
                .filter(|p| !p.is_empty())
                .collect();
            let name = segment_name(bytes, i, key_len);
            // A scheme exempts before `://` only — `https://h.io` keeps,
            // `access_token://0_aa` and `https: foo` both lose the value
            // (review round 7, N1).
            if !(benign_text_name(&run_parts, &name)
                || scheme_name(&name) && rest[key_len..].starts_with(b"://"))
                && let Some((keep, len)) = secret_value(&rest[..key_len], &rest[key_len..])
            {
                // A name that is itself a credential shape — a PAT or a
                // long base64 token wearing `=` as padding — is no name:
                // `a0aa…=used` would keep the token as a kept name, so it
                // dies with its value (round 8, proptest).
                if !secret_spans(&rest[..key_len]).is_empty() {
                    return Some((0, i + key_len + len));
                }
                return Some((key_len + keep, i + key_len + len));
            }
        }
    }
    // A long mixed-case alphanumeric run is a credential shape (API keys, signing
    // keys; one digit suffices — a JWT piece may carry few, review N7); UUIDs are
    // not. Base64's `/ + =` join the run — otherwise they split it into pieces
    // under the limit (review S1-2) — which is also how a webhook path stays one.
    // A run may open on `_` or `-` too: `_` is a word byte, so a base64url token
    // that leads with underscores (`____Aaa-…`) is invisible to any interior
    // scan position unless the run itself starts there (corpus property).
    // `+` opens a run too — it is a base64 byte, and a token that LEADS
    // with it is only readable once the run counts it (corpus property:
    // `++++…` is a 32-char token, not four joiners and a 28-char tail).
    // `/` opens for the same reason: a std-base64 token may lead with it
    // (1 in 64 unpadded 24-byte draws) and the 31-char tail otherwise
    // survives whole (review round 5, finding 8 — the flaky N-B seed was
    // a real leak). A bare `/`-led run still answers to the path checks:
    // `slash_run_dead_offset` demands path evidence, and a credential's
    // own leading slash after whitespace is none.
    if rest
        .first()
        .is_some_and(|b| b.is_ascii_alphanumeric() || matches!(*b, b'_' | b'-' | b'+' | b'/'))
    {
        let run = token_run(rest, b"+/=_-");
        let token = &rest[..run];
        if run >= 32
            && token.iter().any(u8::is_ascii_uppercase)
            && token.iter().any(u8::is_ascii_lowercase)
            && token.iter().any(u8::is_ascii_digit)
            && !looks_like_uuid(token)
        {
            if !token.contains(&b'/') {
                return Some((0, i + run));
            }
            if let Some(dead) = slash_run_dead_offset(bytes, i, token) {
                return Some((dead, i + run));
            }
            // Every segment is name-shaped: a path, a model id, a route —
            // not a credential.
        }
        // A bare lowercase-hex run is a hash or a hex credential — at 32
        // (md5 length) and beyond the review calls the miss a leak (N7,
        // corpus rebalance). A run that continues as a word is a longer
        // identifier, not a hex string; a commit SHA is the accepted cost
        // of the coverage. A digest that SAYS it is one — `sha256:<64hex>`
        // — is a content identifier, not a credential (NF3).
        let hex_run = rest
            .iter()
            .take_while(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(*b))
            .count();
        let said_sha256 = i >= 7 && bytes[i - 7..i].eq_ignore_ascii_case(b"sha256:");
        // A letter or digit after the run continues a longer identifier
        // (`0123abcZ`); a `_` does not — `_<32hex>_` is Markdown-italics
        // decoration around a complete hex credential, not a word join
        // (review round 5). `_` followed by word text still continues it.
        let continues = rest[hex_run..]
            .iter()
            .find(|b| **b != b'_')
            .is_some_and(|b| is_word(*b));
        if hex_run >= 32 && !said_sha256 && !continues {
            return Some((0, i + hex_run));
        }
    }
    None
}

/// A `/`-joined credential run at `i` with token text `token`: `Some(off)`
/// when the run dies — `off` bytes of it may keep — `None` when the run is
/// name-shaped end to end (a path, a model id, a route). A run stays
/// readable only with path evidence — a name-byte segment (`-`/`_`/`.`), or
/// the run sitting inside host or path text: behind a supported `/`
/// (`h.io/…`, one with bytes before it) or a `.` (`example.com/…`). A bare
/// `/` after whitespace is the credential's own leading slash, not a path
/// (review NF1).
fn slash_run_dead_offset(bytes: &[u8], i: usize, token: &[u8]) -> Option<usize> {
    let segments: Vec<&[u8]> = token.split(|b| *b == b'/').collect();
    let name_byte = |b: &u8| matches!(b, b'-' | b'_' | b'.');
    let supported_slash = i >= 2
        && bytes[i - 1] == b'/'
        && (is_word(bytes[i - 2]) || matches!(bytes[i - 2], b'.' | b':' | b'/'));
    let evidence = segments.iter().any(|s| s.iter().any(name_byte))
        || supported_slash
        || (i > 0 && bytes[i - 1] == b'.');
    if !evidence {
        return Some(0);
    }
    // Named like a path part: every `-`/`_`-split piece is name text —
    // alnum/dot bytes only (`+a` and `=x` are credential soup, never a
    // name), and then short, a word, a date/id, or a dotted version (a
    // leading capital is fine; interleaved caps and digit runs are how a
    // generated token spells, not a person). `-`/`_` are run members,
    // never name-proof — `Mistral-7B-Instruct-v0` and
    // `collector-2026-11-20` pass; `T0AB_CDEF12` and `B0CD-EF1234` do not
    // (review R1).
    // …and the keep is a path/model id only when the run carries a real
    // word — a ≥4-char all-lowercase piece somewhere (`mistralai`,
    // `collector`, `services`). A run of name pieces with no word —
    // `a0_Aaa0Aaa-0-A_aA-…` — is a base64url token wearing `-`/`_`, not a
    // name: whole-token survival is the leak the property checks for
    // (review N-A/N-B).
    if segments.iter().all(|s| name_segment(s))
        && segments.iter().any(|s| {
            s.split(|b| matches!(b, b'-' | b'_'))
                .any(|p| p.len() >= 4 && p.iter().all(u8::is_ascii_lowercase))
        })
    {
        return None;
    }
    // The run dies: at most the FIRST segment may keep — and only when it
    // is itself a strict name, and only its own bytes: the `/` after it is
    // a content byte, so `aa0a0a0/` kept whole is already an 8-byte window
    // (the corpus property caught it). Two adjacent keeps would compose a
    // window across the `/` the same way (`aA/0AA0/`), and a mixed-case
    // keep beside a credential is never a name (review R2's measured
    // residual). The byte before the run matters the same way: a run byte
    // there is the token's own text, and `/aa00a0a` read whole is 8
    // bytes — so a keep is only readable behind a non-run boundary
    // (`h.io`'s `.`), never behind `/`, `+`, `=`, `_` or `-`.
    if segments.len() > 1
        && name_run(segments[0])
        && strict_name(segments[0])
        && (i == 0 || !matches!(bytes[i - 1], b'+' | b'/' | b'=' | b'_' | b'-'))
    {
        return Some(segments[0].len());
    }
    Some(0)
}

/// A long hex/lowercase credential run is never name text, whatever its
/// shape: `0123…/Report-V2` is a token plus a report name, and the keep
/// must not carry the credential out of the dying run (review N-A: a
/// strict name is additionally bounded — a keep is under 16 bytes and
/// never a ≥32 hex run).
fn name_run(s: &[u8]) -> bool {
    s.len() < 16
        && !(s.len() >= 32
            && s.iter()
                .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(b)))
}

/// One `-`/`_`-split piece of a name-shaped segment: alnum/dot text that
/// is short, a word, a date/id, or a dotted version.
fn name_piece(p: &[u8]) -> bool {
    if !p.iter().all(|b| b.is_ascii_alphanumeric() || *b == b'.') {
        return false;
    }
    if p.len() < 6 || p.iter().all(u8::is_ascii_lowercase) {
        return true;
    }
    if p.iter().all(u8::is_ascii_digit) {
        return p.len() <= 13;
    }
    (p.iter()
        .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit())
        && p.len() <= 13)
        || (p.contains(&b'.') && p.iter().filter(|b| b.is_ascii_uppercase()).count() <= 2)
        || (p.len() <= 16
            && p.iter().filter(|b| b.is_ascii_uppercase()).count() <= 2
            && p.iter().filter(|b| b.is_ascii_digit()).count() <= 2)
}

/// A `/`-segment is name-shaped when every `-`/`_`-split piece is a
/// [`name_piece`].
fn name_segment(s: &[u8]) -> bool {
    s.len() < 6 && s.iter().all(|b| b.is_ascii_alphanumeric() || *b == b'.')
        || s.split(|b| matches!(b, b'-' | b'_'))
            .all(|p| !p.is_empty() && name_piece(p))
}

/// The keep beside a dying run: no uppercase, every `-`/`_` piece under 6
/// chars, or a dotted version — and the caller's [`name_run`] bound on
/// top (review N-A).
fn strict_name(s: &[u8]) -> bool {
    !s.is_empty()
        && s.iter()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.'))
        && (!s.iter().any(u8::is_ascii_uppercase)
            || s.split(|b| matches!(b, b'-' | b'_'))
                .all(|p| !p.is_empty() && p.len() < 6)
            || (s.contains(&b'.')
                && s.split(|b| *b == b'.')
                    .all(|p| !p.is_empty() && p.len() <= 6)))
}

/// `8-4-4-4-12` hex with dashes is a UUID — an identifier, never a credential —
/// whichever digit count the run carries.
fn looks_like_uuid(token: &[u8]) -> bool {
    const PARTS: [usize; 5] = [8, 4, 4, 4, 12];
    token.iter().all(|b| b.is_ascii_hexdigit() || *b == b'-')
        && token.split(|b| *b == b'-').map(<[u8]>::len).eq(PARTS)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Review round 6, A3: every entry in the default allowlist must map
    /// to `Default` under `treat()` — a credential-namespace change that
    /// withholds a schema-declared operational key is a regression, not
    /// a tightening (`http.status_code` was the case).
    #[test]
    fn default_attributes_survive_treat() {
        let policy = Policy::default();
        for key in DEFAULT_ALLOWED_ATTRIBUTES {
            assert_eq!(
                policy.treat(key),
                KeyTreatment::Default,
                "default attribute {key} is treated as something else"
            );
        }
    }

    #[test]
    fn leaves_ordinary_text_alone_without_allocating() {
        assert_eq!(redact("publisher answered 503 after 2.1s"), None);
        assert_eq!(redact("sk-short"), None);
        // …but only a benign name keeps its value (round 7, N1):
        // `status` is on the list, `tokens`/`secretary` are not.
        assert_eq!(redact("status: degraded"), None);
        assert_eq!(
            redact("tokens=42 secretary: Ana"),
            Some("tokens=[redacted] secretary: [redacted]".to_owned())
        );
    }

    #[test]
    fn redacts_known_credential_shapes() {
        let cases = [
            (
                "Authorization: Bearer abc.def-123456789",
                "Authorization: [redacted]",
            ),
            (
                "got bearer abcdefgh12345678 back",
                "got bearer [redacted] back",
            ),
            // A value ends at whitespace only (round 8): `&x=1` is
            // inside the credential's span, not a second segment.
            ("url?password=hunter2&x=1", "url?password=[redacted]"),
            ("api_key: \"zzz-top\"", "api_key: \"[redacted]\""),
        ];
        for (input, want) in cases {
            assert_eq!(redact(input).as_deref(), Some(want), "input: {input}");
        }
        // Assembled so the source holds no complete scanner-shaped token literal
        // (the same pattern redteam.rs uses).
        for (input, want) in [
            (
                format!("key {} used", concat!("sk-", "abcdefghijklmnop", "1234")),
                "key [redacted] used",
            ),
            (
                format!("aws {} refused", concat!("AKIA", "ABCDEFGH", "IJKLMNOP")),
                "aws [redacted] refused",
            ),
            (
                format!(
                    "jwt {} end",
                    concat!("eyJhbGciOiJIUzI1NiJ9", ".eyJzdWIiOiIxIn0", ".c2lnbmF0dXJl")
                ),
                "jwt [redacted] end",
            ),
            (
                format!("key {} abc", concat!("-----BEGIN ", "PRIVATE KEY-----")),
                "key [redacted]",
            ),
            (
                format!(
                    "ingest {}",
                    concat!("aiops_ik_", "AAAAAAAAAA", "AAAAAAAAAA")
                ),
                "ingest [redacted]",
            ),
        ] {
            assert_eq!(redact(&input).as_deref(), Some(want), "input: {input}");
        }
    }

    #[test]
    fn redacts_the_shapes_the_first_pass_missed() {
        // A URL password may itself contain / ? #: the userinfo runs to the last
        // @ before whitespace (white-hat review S1-2). Under the round-7
        // allowlist the password's own `c=` is a non-benign `name=value`
        // whose span takes the host tail with it — everything after the
        // scheme dies, which is the fail-closed side.
        assert_eq!(
            redact("dial redis://:Zk3/Ab+c=@cache:6379/0").as_deref(),
            Some("dial redis://:[redacted]")
        );
        for (input, want) in [
            ("PGPASSWORD=hunter2 ok", "PGPASSWORD=[redacted] ok"),
            ("accesstoken=hunter2", "accesstoken=[redacted]"),
            ("APITOKEN: hunter2", "APITOKEN: [redacted]"),
            (
                "ASP.NET_SessionId=abc123 x",
                "ASP.NET_SessionId=[redacted] x",
            ),
            ("connect.sid=abc123 x", "connect.sid=[redacted] x"),
            ("laravel_session=abc123 x", "laravel_session=[redacted] x"),
            ("_app_session=abc123 x", "_app_session=[redacted] x"),
            // A cookie line is all credential, to its line's end.
            (
                "Cookie: theme=dark; connect.sid=abc123",
                "Cookie: [redacted]",
            ),
            // A secret key's JSON object value is the whole object — and
            // an unquoted value ends at whitespace only (round 8), so the
            // line's own closing brace is inside the credential's span.
            (
                "got {\"secret\": {\"value\":\"hunter2\"}}",
                "got {\"secret\": [redacted]",
            ),
        ] {
            assert_eq!(redact(input).as_deref(), Some(want), "input: {input}");
        }
        // Base64 carries / + and = padding; a path joined on / is one run
        // (webhook URLs; assembled so no scanner-shaped literal sits in source).
        assert_eq!(
            redact(&format!(
                "sig {} end",
                concat!(
                    "aB3xY9", "+Qw/ER", "TyuiopAS", "DFGHJKLz", "xcvbnm12", "34567890", "=="
                )
            ))
            .as_deref(),
            Some("sig [redacted] end")
        );
        assert_eq!(
            redact("GET https://hooks.example.com/services/T0ABCDEF12/B0CDEF1234/xyZab").as_deref(),
            Some("GET https://hooks.example.com[redacted]")
        );
    }

    #[test]
    fn an_at_inside_json_is_not_userinfo_and_the_keyed_secret_still_dies() {
        // N1: the last '@' belongs to the email, so the implied "user part"
        // `a.io/token?client_secret=Zq81aa","user` is not userinfo (it holds
        // '/', '?', '"'). The url_password branch must decline so the keyed
        // pass sees client_secret — and the email stays, it is no credential.
        let text = r#"{"url":"https://a.io/token?client_secret=Zq81aa","user":"ana@x.io"}"#;
        let out = redact(text).unwrap_or_else(|| panic!("{text:?} must redact"));
        assert!(!out.contains("Zq81aa"), "{text:?} → {out:?}");
        // An unquoted credential value ends at whitespace only (round 8):
        // the rest of the JSON line — the quote, the `user` pair and the
        // email inside it — is inside the credential's own span. The
        // email is no credential on its own: alone, nothing redacts.
        assert_eq!(redact(r#"{"user":"ana@x.io"}"#), None);
        // A real userinfo password still dies, / ? # inside included (S1-2) —
        // and under round 7 its `c=` takes the host tail with it.
        assert_eq!(
            redact("dial redis://:Zk3/Ab+c=@cache:6379/0").as_deref(),
            Some("dial redis://:[redacted]")
        );
    }

    #[test]
    fn a_value_ending_in_an_escape_never_slices_past_the_end() {
        // N2: `{"…\` left json_object_len returning len+1 — redact then sliced
        // `text[copied..]` past the end and panicked (CatchPanicLayer logging
        // the unredacted input on the way out).
        let _ = redact("token: {\"\\");
        let _ = redact("secret={\"a\":\"b\\");
        let _ = redact("password: \"\\");
    }

    #[test]
    fn paths_and_model_ids_in_free_text_are_not_secrets() {
        // N4: a `/`-joined run is not a credential by shape alone — paths,
        // model ids and URL paths are long mixed runs too. A run with path
        // evidence stays readable only when every segment is name-shaped;
        // when it dies, at most a strict-name first segment keeps.
        for text in [
            "model mistralai/Mistral-7B-Instruct-v0.3 refused the prompt",
            "model mistralai/Mixtral-8x22B-Instruct-v0p1 refused the prompt",
            "read /var/log/aiops-collector/RunId42-Error/trace-2026.log tail",
            "GET /api/v2/ops-run/RunId42/status 200",
            "release/2024-11-20/publish ok",
        ] {
            assert_eq!(redact(text), None, "{text:?} is operational text");
        }
        // A webhook path still dies — the `.`-evidenced run keeps its
        // name-shaped first segment (`com`) and kills the segments no
        // human would name.
        assert_eq!(
            redact("GET https://hooks.example.com/services/T0ABCDEF12/B0CDEF1234/xyZab").as_deref(),
            Some("GET https://hooks.example.com[redacted]")
        );
        // Base64 `+`/`/`/`=` still keeps a bare blob one run (S1-2).
        assert_eq!(
            redact(&format!(
                "sig {} end",
                concat!(
                    "aB3xY9", "+Qw/ER", "TyuiopAS", "DFGHJKLz", "xcvbnm12", "34567890", "=="
                )
            ))
            .as_deref(),
            Some("sig [redacted] end")
        );
    }

    #[test]
    fn the_encoded_and_split_shapes_the_review_found() {
        // N7a: a fully percent-encoded JSON secret — the key and separator
        // are escape bytes, invisible to the raw scanner.
        let encoded = "%7B%22client_secret%22%3A%22Zq81aa%22%7D";
        let out = redact(&format!("got {encoded}"))
            .unwrap_or_else(|| panic!("encoded secret must die: {encoded}"));
        assert!(!out.contains("Zq81aa"), "{encoded} → {out:?}");
        // N7b: a secret key whose value is a JSON array — like `{`, the
        // whole container is credential.
        assert_eq!(
            redact(r#"{"auth": ["hunter2", "hunter3"]}"#).as_deref(),
            Some(r#"{"auth": [redacted]}"#)
        );
        // N7c + round 8: `,` `;` `&` and quotes are credential bytes —
        // an unquoted value ends at whitespace ONLY, so the whole tail
        // is inside the one span (`password=hunter&2xyz` keeps nothing).
        assert_eq!(
            redact("password=hunter2,theme=dark;sid=abc123&x=1").as_deref(),
            Some("password=[redacted]")
        );
        // N7d: a bare lowercase-hex run is a credential shape at 40+ chars —
        // a commit-length SHA is the accepted cost (hashes name nothing a
        // caller can spend).
        let hex = "a".repeat(40);
        assert_eq!(
            redact(&format!("signing {hex} done")).as_deref(),
            Some("signing [redacted] done")
        );
        // N7e: a base64url piece with a single digit — the JWT-signature
        // tail the two-digit rule missed — and a split `eyJ` run.
        let piece = "aB".repeat(16) + "3";
        assert_eq!(
            redact(&format!("sig {piece} end")).as_deref(),
            Some("sig [redacted] end"),
            "base64url run ≥32 with _ or - needs only one digit"
        );
    }

    #[test]
    fn keeps_multibyte_text_intact_around_a_redaction() {
        assert_eq!(
            redact("café token=s3cr3t ünïcode").as_deref(),
            Some("café token=[redacted] ünïcode")
        );
    }

    #[test]
    fn default_deny_with_opt_in() {
        let policy = Policy {
            opt_in_keys: vec!["customer.tier".into()],
        };
        assert_eq!(policy.treat("http.route"), KeyTreatment::Default);
        assert_eq!(policy.treat("customer.tier"), KeyTreatment::OptIn);
        assert_eq!(policy.treat("prompt"), KeyTreatment::Withheld);
        assert_eq!(policy.treat("llm.output"), KeyTreatment::Withheld);
    }

    /// REDACTION-POLICY: a credential-named key is withheld whatever the
    /// caller opts in — the closed rule beats both lists.
    #[test]
    fn credential_keys_are_always_withheld() {
        let policy = Policy {
            opt_in_keys: vec![
                "password".into(),
                "x-api-key".into(),
                "customer.tier".into(),
            ],
        };
        for key in [
            "password",
            "x-api-key",
            "api_token",
            "client_secret",
            "PGPASSWORD",
            "accessToken",
            "Cookie",
            "Authorization",
        ] {
            assert_eq!(
                policy.treat(key),
                KeyTreatment::Withheld,
                "{key} names a credential — withheld even opted in"
            );
        }
        // …and a non-credential opt-in still lands.
        assert_eq!(policy.treat("customer.tier"), KeyTreatment::OptIn);
        assert_eq!(policy.treat("tool.name"), KeyTreatment::Default);
    }
}
