//! Loopback SurrealDB client over the `/sql` HTTP endpoint. PROPOSED.
//!
//! Ported (not linked) from the hackathon repo so the engine does not depend
//! on it. Sources, at MetaSuperIntelligenceLabs-GlobalHack-A-thon-SoloDevTrack
//! commit 8723065c24b527daa11a379dc18bf8d4181e8883:
//!   globalmind-runtime/src/store.rs     sha256 babd4bf0594166e3fe04a108e8f9a3d9626e1f86b925af04086760e6165a3ae6
//!     (StoreConfig, validate, parse_host_port, http_post, sql, token, ident,
//!      sq, record, record_ref, optional_string, bytes_literal, json_bytes)
//!   globalmind-runtime/src/identity.rs  sha256 08864d85442ad4c9aa373649fbbec18a27181e06bfb74e21af92e5f75f7093cb
//!     (Digest, RecordId)
//! Changes from the source: environment variables are `RT_SURREAL_*` (falling
//! back to `GLOBALMIND_SURREAL_*`), the default database is `rt_v2_dev`, the
//! HTTP reader accepts chunked bodies and any 2xx status, signin tries the
//! root level then the namespace/database level for any user name, and
//! `Debug` redacts the password.
//!
//! Safety rules kept from the source: loopback endpoints only, user and
//! password supplied together or not at all, and `hypermind/core` refused
//! unless explicitly overridden.

use serde_json::Value;
use sha2::{Digest as _, Sha256};
use std::fmt;
use std::io::{Read, Write};
use std::net::TcpStream;
use std::time::Duration;

/// 64 lowercase hex characters (SHA-256).
#[derive(Clone, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub struct Digest(String);

impl Digest {
    pub fn parse(value: impl Into<String>) -> Result<Self, String> {
        let value = value.into();
        if value.len() != 64 || !value.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b)) {
            return Err("digest must be exactly 64 lowercase hexadecimal characters".into());
        }
        Ok(Self(value))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }

    pub fn sha256(bytes: &[u8]) -> Self {
        Self(hex(&Sha256::digest(bytes)))
    }

    pub fn from_bytes(bytes: &[u8; 32]) -> Self {
        Self(hex(bytes))
    }
}

impl fmt::Display for Digest {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// Record key: 1..=128 of `[A-Za-z0-9_.-]`.
#[derive(Clone, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub struct RecordId(String);

impl RecordId {
    pub fn parse(value: impl Into<String>) -> Result<Self, String> {
        let value = value.into();
        if value.is_empty()
            || value.len() > 128
            || !value.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-' | b'.'))
        {
            return Err("record id must be 1..=128 ASCII letters, digits, dot, underscore, or hyphen".into());
        }
        Ok(Self(value))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for RecordId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

pub fn hex(bytes: &[u8]) -> String {
    let mut s = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        use std::fmt::Write as _;
        write!(&mut s, "{b:02x}").expect("String write");
    }
    s
}

pub fn unhex(s: &str) -> Result<Vec<u8>, String> {
    if !s.len().is_multiple_of(2) {
        return Err("hex string has odd length".into());
    }
    (0..s.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&s[i..i + 2], 16).map_err(|e| format!("bad hex: {e}")))
        .collect()
}

#[derive(Clone)]
pub struct StoreConfig {
    pub endpoint: String,
    pub namespace: String,
    pub database: String,
    pub username: Option<String>,
    pub password: Option<String>,
    pub allow_quarantined_core: bool,
}

impl fmt::Debug for StoreConfig {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("StoreConfig")
            .field("endpoint", &self.endpoint)
            .field("namespace", &self.namespace)
            .field("database", &self.database)
            .field("username", &self.username)
            .field("password", &self.password.as_ref().map(|_| "<redacted>"))
            .field("allow_quarantined_core", &self.allow_quarantined_core)
            .finish()
    }
}

fn env2(primary: &str, fallback: &str) -> Option<String> {
    std::env::var(primary).ok().or_else(|| std::env::var(fallback).ok())
}

impl StoreConfig {
    /// `RT_SURREAL_{URL,NS,DB,USER,PASS}`, each falling back to the
    /// `GLOBALMIND_SURREAL_*` variable of the same suffix.
    pub fn from_env() -> Self {
        Self {
            endpoint: env2("RT_SURREAL_URL", "GLOBALMIND_SURREAL_URL").unwrap_or_else(|| "http://127.0.0.1:8000".into()),
            namespace: env2("RT_SURREAL_NS", "GLOBALMIND_SURREAL_NS").unwrap_or_else(|| "hypermind".into()),
            database: env2("RT_SURREAL_DB", "GLOBALMIND_SURREAL_DB").unwrap_or_else(|| "rt_v2_dev".into()),
            username: env2("RT_SURREAL_USER", "GLOBALMIND_SURREAL_USER"),
            password: env2("RT_SURREAL_PASS", "GLOBALMIND_SURREAL_PASS"),
            allow_quarantined_core: std::env::var("GLOBALMIND_ALLOW_QUARANTINED_CORE").is_ok_and(|v| v == "1"),
        }
    }

    fn validate(&self) -> Result<(), String> {
        if self.namespace.is_empty() || self.database.is_empty() {
            return Err("SurrealDB namespace and database must be non-empty".into());
        }
        if self.database == "core" && !self.allow_quarantined_core {
            return Err("hypermind/core is quarantined; use an isolated database or set the explicit override".into());
        }
        match (&self.username, &self.password) {
            (Some(_), Some(_)) | (None, None) => Ok(()),
            _ => Err("SurrealDB username and password must be supplied together".into()),
        }
    }
}

#[derive(Clone, Debug)]
pub struct SurrealStore {
    config: StoreConfig,
    host: String,
    port: u16,
}

impl SurrealStore {
    pub fn connect(config: StoreConfig) -> Result<Self, String> {
        config.validate()?;
        let (host, port) = parse_host_port(&config.endpoint)?;
        Ok(Self { config, host, port })
    }

    pub fn config(&self) -> &StoreConfig {
        &self.config
    }

    /// Run `query` in this namespace/database; one JSON result per statement.
    pub fn sql(&self, query: &str) -> Result<Vec<Value>, String> {
        let token = self.token()?;
        let body = format!("USE NS {} DB {}; {query}", ident(&self.config.namespace), ident(&self.config.database));
        let response = http_post(&self.host, self.port, "/sql", "text/plain", &body, token.as_deref())?;
        let parsed: Value = serde_json::from_str(&response).map_err(|e| format!("invalid SurrealDB response: {e}"))?;
        let statements = parsed.as_array().ok_or_else(|| "SurrealDB response was not a statement array".to_string())?;
        let mut results = Vec::new();
        for (index, statement) in statements.iter().enumerate() {
            if index == 0 {
                continue; // USE
            }
            if statement.get("status").and_then(Value::as_str) == Some("ERR") {
                let result = statement.get("result").cloned().unwrap_or(Value::Null);
                return Err(format!("SurrealDB statement {index} failed: {result}"));
            }
            results.push(statement.get("result").cloned().unwrap_or(Value::Null));
        }
        Ok(results)
    }

    /// First statement's result.
    pub fn one(&self, query: &str) -> Result<Value, String> {
        self.sql(query)?.into_iter().next().ok_or_else(|| "SurrealDB returned no result".into())
    }

    /// Rows of the first statement (an array result).
    pub fn rows(&self, query: &str) -> Result<Vec<Value>, String> {
        match self.one(query)? {
            Value::Array(rows) => Ok(rows),
            Value::Null => Ok(Vec::new()),
            other => Err(format!("expected rows, got {other}")),
        }
    }

    fn token(&self) -> Result<Option<String>, String> {
        let (username, password) = match (&self.config.username, &self.config.password) {
            (Some(u), Some(p)) => (u, p),
            _ => return Ok(None),
        };
        let root = format!("{{\"user\":{},\"pass\":{}}}", sq(username), sq(password));
        let response = match http_post(&self.host, self.port, "/signin", "application/json", &root, None) {
            Ok(r) => r,
            Err(_) => {
                let scoped = format!(
                    "{{\"user\":{},\"pass\":{},\"ns\":{},\"db\":{}}}",
                    sq(username),
                    sq(password),
                    sq(&self.config.namespace),
                    sq(&self.config.database)
                );
                http_post(&self.host, self.port, "/signin", "application/json", &scoped, None)?
            }
        };
        let value: Value = serde_json::from_str(&response).map_err(|e| format!("invalid signin response: {e}"))?;
        value
            .get("token")
            .and_then(Value::as_str)
            .map(|t| Some(t.to_string()))
            .ok_or_else(|| "SurrealDB signin did not return a token".into())
    }
}

pub fn ident(value: &str) -> String {
    if value.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_') {
        value.to_string()
    } else {
        format!("`{}`", value.replace('`', ""))
    }
}

fn parse_host_port(endpoint: &str) -> Result<(String, u16), String> {
    let endpoint = endpoint
        .strip_prefix("http://")
        .ok_or_else(|| "only loopback HTTP SurrealDB endpoints are supported".to_string())?;
    let host_port = endpoint.split('/').next().unwrap_or(endpoint);
    let (host, port) = host_port.rsplit_once(':').ok_or_else(|| "SurrealDB endpoint must include a port".to_string())?;
    let port = port.parse::<u16>().map_err(|e| format!("invalid SurrealDB port: {e}"))?;
    if host != "127.0.0.1" && host != "localhost" {
        return Err("only loopback SurrealDB endpoints are admitted".into());
    }
    Ok((host.to_string(), port))
}

fn http_post(host: &str, port: u16, path: &str, content_type: &str, body: &str, token: Option<&str>) -> Result<String, String> {
    let address = format!("{host}:{port}");
    let mut stream = TcpStream::connect(&address).map_err(|e| format!("connect {address}: {e}"))?;
    stream.set_read_timeout(Some(Duration::from_secs(60))).map_err(|e| e.to_string())?;
    stream.set_write_timeout(Some(Duration::from_secs(60))).map_err(|e| e.to_string())?;
    let authorization = token.map(|t| format!("\r\nAuthorization: Bearer {t}")).unwrap_or_default();
    let request = format!(
        "POST {path} HTTP/1.1\r\nHost: {address}\r\nContent-Type: {content_type}\r\nAccept: application/json\r\nContent-Length: {}{authorization}\r\nConnection: close\r\n\r\n",
        body.len()
    );
    stream.write_all(request.as_bytes()).map_err(|e| format!("SurrealDB write failed: {e}"))?;
    stream.write_all(body.as_bytes()).map_err(|e| format!("SurrealDB write failed: {e}"))?;
    let mut response = Vec::new();
    stream.read_to_end(&mut response).map_err(|e| format!("SurrealDB read failed: {e}"))?;
    let split = response
        .windows(4)
        .position(|w| w == b"\r\n\r\n")
        .ok_or_else(|| "SurrealDB response had no body separator".to_string())?;
    let head = String::from_utf8_lossy(&response[..split]).to_string();
    let status_line = head.lines().next().unwrap_or("");
    let code = status_line.split_whitespace().nth(1).unwrap_or("");
    if code == "401" || code == "403" {
        return Err("SurrealDB authentication failed".into());
    }
    let raw = &response[split + 4..];
    let chunked = head.lines().any(|l| {
        let l = l.to_ascii_lowercase();
        l.starts_with("transfer-encoding:") && l.contains("chunked")
    });
    let body = if chunked { dechunk(raw)? } else { raw.to_vec() };
    if !code.starts_with('2') {
        let detail: String = String::from_utf8_lossy(&body).chars().take(300).collect();
        return Err(format!("SurrealDB request failed: {status_line} {detail}"));
    }
    String::from_utf8(body).map_err(|e| format!("SurrealDB response was not UTF-8: {e}"))
}

fn dechunk(mut raw: &[u8]) -> Result<Vec<u8>, String> {
    let mut out = Vec::new();
    loop {
        let eol = raw.windows(2).position(|w| w == b"\r\n").ok_or("bad chunk header")?;
        let size_text = String::from_utf8_lossy(&raw[..eol]);
        let size = usize::from_str_radix(size_text.split(';').next().unwrap_or("").trim(), 16)
            .map_err(|e| format!("bad chunk size: {e}"))?;
        raw = &raw[eol + 2..];
        if size == 0 {
            return Ok(out);
        }
        if raw.len() < size + 2 {
            return Err("truncated chunk".into());
        }
        out.extend_from_slice(&raw[..size]);
        raw = &raw[size + 2..];
    }
}

/// `table:`key`` for use inside SurrealQL text.
pub fn record(table: &str, id: &RecordId) -> String {
    format!("{table}:`{}`", id.as_str())
}

/// Plain `table:key` as SurrealDB serializes record links in results.
pub fn record_ref(table: &str, id: &RecordId) -> String {
    format!("{table}:{}", id.as_str())
}

pub fn optional_string(value: Option<&str>) -> String {
    value.map_or_else(|| "NONE".into(), sq)
}

/// SurrealQL bytes literal.
pub fn bytes_literal(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(3 + bytes.len() * 2);
    out.push_str("b\"");
    for b in bytes {
        use std::fmt::Write as _;
        write!(&mut out, "{b:02X}").expect("String write");
    }
    out.push('"');
    out
}

/// A bytes field as returned in JSON (array of 0..=255).
pub fn json_bytes(value: Option<&Value>, field: &str) -> Result<Vec<u8>, String> {
    value
        .and_then(Value::as_array)
        .ok_or_else(|| format!("{field} is not a byte array"))?
        .iter()
        .map(|v| v.as_u64().and_then(|v| u8::try_from(v).ok()).ok_or_else(|| format!("{field} contains a non-byte value")))
        .collect()
}

/// JSON string literal (valid SurrealQL string).
pub fn sq(value: &str) -> String {
    serde_json::to_string(value).unwrap_or_else(|_| "\"\"".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn base() -> StoreConfig {
        StoreConfig {
            endpoint: "http://127.0.0.1:8000".into(),
            namespace: "hypermind".into(),
            database: "rt_v2_dev".into(),
            username: None,
            password: None,
            allow_quarantined_core: false,
        }
    }

    #[test]
    fn config_rules() {
        assert!(SurrealStore::connect(base()).is_ok());
        let mut c = base();
        c.database = "core".into();
        assert!(SurrealStore::connect(c.clone()).is_err(), "core is quarantined");
        c.allow_quarantined_core = true;
        assert!(SurrealStore::connect(c).is_ok());
        let mut c = base();
        c.username = Some("u".into());
        assert!(SurrealStore::connect(c).is_err(), "user without password");
        let mut c = base();
        c.endpoint = "http://10.0.0.5:8000".into();
        assert!(SurrealStore::connect(c).is_err(), "non-loopback");
        let mut c = base();
        c.endpoint = "https://127.0.0.1:8000".into();
        assert!(SurrealStore::connect(c).is_err(), "https not supported");
    }

    #[test]
    fn debug_redacts_password() {
        let mut c = base();
        c.username = Some("u".into());
        c.password = Some("hunter2".into());
        assert!(!format!("{c:?}").contains("hunter2"));
    }

    #[test]
    fn literals_and_ids() {
        assert_eq!(bytes_literal(&[0, 255, 16]), "b\"00FF10\"");
        assert_eq!(sq("a\"b"), "\"a\\\"b\"");
        assert_eq!(ident("rt_v2_dev"), "rt_v2_dev");
        assert_eq!(ident("a-b"), "`a-b`");
        assert!(RecordId::parse("rtkvs-00ff").is_ok());
        assert!(RecordId::parse("a b").is_err());
        assert!(RecordId::parse("x".repeat(129)).is_err());
        assert_eq!(unhex(&hex(&[1, 2, 254])).unwrap(), vec![1, 2, 254]);
        assert!(Digest::parse(Digest::sha256(b"x").as_str()).is_ok());
        assert!(Digest::parse("ABC").is_err());
        let j = serde_json::json!([1, 2, 255]);
        assert_eq!(json_bytes(Some(&j), "f").unwrap(), vec![1, 2, 255]);
        assert!(json_bytes(Some(&serde_json::json!([256])), "f").is_err());
    }

    #[test]
    fn dechunk_roundtrip() {
        assert_eq!(dechunk(b"3\r\nabc\r\n2\r\nde\r\n0\r\n\r\n").unwrap(), b"abcde");
        assert!(dechunk(b"5\r\nab\r\n").is_err());
    }
}
