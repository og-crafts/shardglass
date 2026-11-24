use crate::store::{Cluster, Secret};
use futures_util::StreamExt;
use serde::Serialize;
use std::{error::Error as _, time::{Duration, Instant}};

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Answer { pub status: u16, pub ms: u64, pub body: String, pub product: String, pub truncated: bool }
pub const MAX: usize = 32 * 1024 * 1024;

pub fn describe(e: &reqwest::Error) -> String {
    let (mut m, mut s) = (if e.is_timeout() { "No answer in time".to_string() } else if e.is_connect() { "Couldn’t connect".into() } else { "The request failed".into() }, e.source());
    while let Some(x) = s { let t = x.to_string(); if !m.contains(&t) { m.push_str(": "); m.push_str(&t); } s = x.source(); }
    m
}

pub fn check_url(url: &str) -> Result<reqwest::Url, String> {
    let u = reqwest::Url::parse(url.trim()).map_err(|_| "The address should look like https://host:9200.".to_string())?;
    if !["http", "https"].contains(&u.scheme()) || u.host_str().is_none() { return Err("The address should start with http:// or https://.".into()); }
    if !u.username().is_empty() || u.password().is_some() { return Err("Put the user name and password in their own fields, not in the address.".into()); }
    if u.query().is_some() || u.fragment().is_some() { return Err("The address can’t have ? or #.".into()); }
    Ok(u)
}

pub fn client(c: &Cluster, s: &Secret) -> Result<reqwest::Client, String> {
    // No redirects: credentials go only to the address the person typed.
    let mut b = reqwest::Client::builder().redirect(reqwest::redirect::Policy::none()).timeout(Duration::from_secs(c.timeout_s.clamp(1, 600)))
        .connect_timeout(Duration::from_secs(10)).danger_accept_invalid_certs(c.insecure).user_agent(concat!("Shardglass/", env!("CARGO_PKG_VERSION")));
    b = if c.proxy.trim().is_empty() { b.no_proxy() } else { b.proxy(check_url(&c.proxy).map_err(|e| format!("Proxy: {e}")).and_then(|_| reqwest::Proxy::all(c.proxy.trim()).map_err(|_| "The proxy address isn’t valid.".to_string()))?) };
    if !c.ca_pem.trim().is_empty() { for x in reqwest::Certificate::from_pem_bundle(c.ca_pem.as_bytes()).map_err(|_| "The CA certificate couldn’t be read.".to_string())? { b = b.add_root_certificate(x); } }
    if !s.client_cert.is_empty() { b = b.identity(reqwest::Identity::from_pem(format!("{}\n{}", s.client_cert, s.client_key).as_bytes()).map_err(|_| "The client certificate or key couldn’t be read.".to_string())?); }
    b.build().map_err(|e| describe(&e))
}

pub async fn send(http: &reqwest::Client, c: &Cluster, s: &Secret, method: &str, path: &str, body: Option<&str>) -> Result<Answer, String> {
    let base = check_url(&c.url)?;
    let p = format!("{}/{}", base.as_str().trim_end_matches('/'), path.trim_start_matches('/'));
    let url = reqwest::Url::parse(&p).map_err(|_| "The path isn’t valid.".to_string())?;
    if url.origin() != base.origin() { return Err("The path leads to another server.".into()); }
    let mut r = http.request(reqwest::Method::from_bytes(method.to_ascii_uppercase().as_bytes()).map_err(|_| "Unknown method.".to_string())?, url);
    r = match c.auth.as_str() {
        "basic" => r.basic_auth(&c.username, Some(&s.password)),
        "apikey" => r.header("authorization", format!("ApiKey {}", s.api_key)),
        "bearer" => r.bearer_auth(&s.token),
        _ => r,
    };
    if let Some(b) = body.filter(|b| !b.trim().is_empty()) {
        let nd = ["_bulk", "_msearch", "_msearch/template"].iter().any(|x| path.split('?').next().unwrap_or("").ends_with(x));
        let mut text = b.to_string(); if nd && !text.ends_with('\n') { text.push('\n') }
        r = r.header("content-type", if nd { "application/x-ndjson" } else { "application/json" }).body(text);
    }
    let t = Instant::now();
    let res = r.send().await.map_err(|e| describe(&e))?;
    let status = res.status().as_u16();
    let product = res.headers().get("x-elastic-product").and_then(|h| h.to_str().ok()).unwrap_or("").to_string();
    let (mut buf, mut truncated, mut st) = (Vec::new(), false, res.bytes_stream());
    while let Some(x) = st.next().await {
        buf.extend_from_slice(&x.map_err(|e| describe(&e))?);
        if buf.len() > MAX { buf.truncate(MAX); truncated = true; break; }
    }
    Ok(Answer { status, ms: t.elapsed().as_millis() as u64, body: String::from_utf8_lossy(&buf).into_owned(), product, truncated })
}
