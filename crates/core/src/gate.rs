//! What a request can do, judged by its endpoint. Anything not recognised is `Unknown` and AI never gets it.
// One arm per endpoint reads better here than merged conditions, even when two arms give the same class.
#![allow(clippy::if_same_then_else, clippy::match_like_matches_macro)]

use serde::Serialize;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Class { Read, Write, Admin, Destructive, Unknown }

/// Path segments after decoding. Refuses everything that a server or proxy could read differently from us.
pub fn segments(path: &str) -> Result<Vec<String>, String> {
    if path.split('?').next().unwrap_or("").contains("://") || path.starts_with("//") { return Err("Use a path, not a full address.".into()); }
    let p = path.split('?').next().unwrap_or("");
    if path.contains('#') || path.contains('\\') || path.chars().any(|c| c.is_control() || c.is_whitespace()) {
        return Err("The path has characters that can’t be sent.".into());
    }
    let p = p.strip_prefix('/').unwrap_or(p);
    let p = p.strip_suffix('/').unwrap_or(p);
    if p.is_empty() { return Ok(vec![]); }
    let raws: Vec<&str> = p.split('/').collect();
    raws.iter().enumerate().map(|(n, raw)| {
        let s = decode(raw)?;
        // document ids are often addresses
        if n == 2 && ["_doc", "_create", "_update", "_source"].contains(&raws[1]) && !s.is_empty() && !s.contains("..") && s != "." && !s.chars().any(|c| c.is_control() || c == '\\') { return Ok(s); }
        if s.is_empty() || s == "." || s == ".." { return Err("The path has an empty or relative part.".into()); }
        if s.chars().any(|c| c.is_control() || c == '\\' || c == '%') || s.contains('/') && !s.starts_with('<') {
            return Err("The path has an encoded character that isn’t allowed.".into());
        }
        Ok(s)
    }).collect()
}

fn decode(s: &str) -> Result<String, String> {
    let b = s.as_bytes();
    let (mut out, mut i) = (Vec::with_capacity(b.len()), 0);
    while i < b.len() {
        if b[i] == b'%' {
            let hex = b.get(i + 1..i + 3).and_then(|h| std::str::from_utf8(h).ok()).filter(|h| h.bytes().all(|c| c.is_ascii_hexdigit()));
            out.push(u8::from_str_radix(hex.ok_or("The path has a broken % code.")?, 16).unwrap());
            i += 3;
        } else { out.push(b[i]); i += 1; }
    }
    String::from_utf8(out).map_err(|_| "The path isn’t valid text.".into())
}

pub fn classify(method: &str, path: &str, body: &str) -> Result<Class, String> {
    use Class::*;
    let segs = segments(path)?;
    let s: Vec<&str> = segs.iter().map(String::as_str).collect();
    let m = method.to_ascii_uppercase();
    if !["GET", "HEAD", "POST", "PUT", "DELETE"].contains(&m.as_str()) { return Err(format!("Method {method} isn’t supported.")); }
    let get = m == "GET" || m == "HEAD";
    let (post, put, del) = (m == "POST", m == "PUT", m == "DELETE");

    // Endpoints that act the same wherever they stand: the first `_name` in the path.
    let at = s.iter().position(|x| x.starts_with('_') && *x != "_all");
    let Some(at) = at else {
        // "/" or "/index"
        return Ok(match s.len() {
            0 => if get { Read } else { Unknown },
            1 => if get { Read } else if put { Admin } else if del { Destructive } else { Unknown },
            _ => Unknown, // typed documents (old servers): never guessed
        });
    };
    if at > 1 { return Ok(Unknown); }
    let api = s[at];
    let rest = &s[at + 1..];
    let sub = rest.first().copied().unwrap_or("");
    let last = rest.last().copied().unwrap_or("");
    let gp = get || post;
    Ok(match api {
        // GET also accepts a body on these, and POST only reads
        "_search" if sub == "scroll" && del => Write,
        "_search" if rest.is_empty() || sub == "template" || sub == "scroll" => if gp { Read } else { Unknown },
        "_msearch" | "_count" | "_mget" | "_field_caps" | "_explain" | "_termvectors" | "_mtermvectors" | "_rank_eval"
            | "_validate" | "_analyze" | "_search_shards" | "_render" | "_terms_enum" => if gp { Read } else { Unknown },
        "_async_search" => if gp { Read } else if del { Write } else { Unknown },
        "_pit" => if post { Read } else if del { Write } else { Unknown },
        "_query" => if last == "stop" { if post { Write } else { Unknown } } else if (post && (rest.is_empty() || sub == "async")) || get { Read } else if del { Write } else { Unknown },
        "_sql" => if gp && (rest.is_empty() || sub == "translate" || sub == "async") && sql_reads(body, sub) { Read }
            else if post && sub == "close" { Write } else { Unknown },
        "_cat" | "_resolve" => if get { Read } else { Unknown },
        "_doc" | "_create" | "_update" | "_source" => match () {
            _ if get && (api == "_doc" || api == "_source") => Read,
            _ if del && api == "_doc" => Destructive,
            _ if (post || put) && api != "_source" => if api == "_update" && body.contains("script") { Destructive } else { Write },
            _ => Unknown,
        },
        "_bulk" => if post || put { if bulk_deletes(body) || body.contains("\"script\"") { Destructive } else { Write } } else { Unknown },
        "_update_by_query" | "_delete_by_query" | "_reindex" => if post {
            if api == "_reindex" && last != "_rethrottle" { Admin } else { Destructive } } else { Unknown },
        "_refresh" | "_flush" => if gp { Write } else { Unknown },
        "_cache" => if post && sub == "clear" { Write } else { Unknown },
        "_forcemerge" | "_open" | "_rollover" | "_shrink" | "_split" | "_clone" | "_block" | "_unfreeze" => if post || put { Admin } else { Unknown },
        "_close" => if post { Destructive } else { Unknown },
        "_aliases" if post && body.contains("remove_index") => Destructive,
        "_mapping" | "_mappings" | "_settings" | "_alias" | "_aliases" => if get { Read } else if put || post || del { Admin } else { Unknown },
        "_stats" | "_segments" | "_recovery" | "_shard_stores" => if get { Read } else { Unknown },
        "_index_template" | "_component_template" | "_template" | "_ilm" | "_slm" | "_ingest" | "_data_stream" | "_scripts" | "_enrich"
            => if get || (post && simulates(api, rest)) { Read }
               else if del { Destructive } else if put || post { Admin } else { Unknown },
        "_snapshot" => if get { Read } else if del { Destructive }
            else if post && (last == "_restore" || last == "_cleanup") { Destructive }
            else if put || post { Admin } else { Unknown },
        "_nodes" => if get { Read } else if post { Admin } else { Unknown },
        "_cluster" => match sub {
            "allocation" if gp => Read,
            _ if get => Read,
            "settings" | "reroute" if put || post => Admin,
            "voting_config_exclusions" => Destructive,
            _ => Unknown,
        },
        "_tasks" => if get { Read } else if post && last == "_cancel" { Admin } else { Unknown },
        "_license" | "_xpack" | "_health_report" | "_ml" | "_transform" | "_watcher" | "_ccr" | "_remote" | "_migration" | "_autoscaling" | "_features"
            => if get { Read } else { Unknown },
        "_security" => match sub {
            "_authenticate" if get => Read,
            "user" if gp && last == "_has_privileges" => Read,
            _ => Unknown,
        },
        "_plugins" | "_opendistro" => match sub {
            "_ppl" | "_sql" if post && (rest.len() == 1 || last == "_explain") && sql_reads(body, sub) => Read,
            "_ism" => if get { Read } else if post && rest.get(1) == Some(&"explain") { Read } else if del { Destructive } else if put || post { Admin } else { Unknown },
            _ => Unknown,
        },
        _ => Unknown,
    })
}

fn simulates(api: &str, rest: &[&str]) -> bool {
    match (api, rest) {
        ("_index_template", ["_simulate"] | ["_simulate", _] | ["_simulate_index", _]) | ("_ingest", ["_simulate"] | ["pipeline", "_simulate"] | ["pipeline", _, "_simulate"]) => true,
        _ => false,
    }
}

/// PPL has commands that train models or write; only plain ones count as reading. A | inside text is refused too.
pub fn ppl_reads(q: &str) -> bool {
    q.split('|').enumerate().all(|(n, s)| {
        let w = s.trim().split(|c: char| !c.is_ascii_alphabetic()).next().unwrap_or("").to_ascii_lowercase();
        if n == 0 { ["source", "search", "describe", "show"].contains(&w.as_str()) } else { ["where", "fields", "stats", "sort", "head", "eval", "dedup", "rename", "top", "rare"].contains(&w.as_str()) }
    })
}

/// SQL and PPL: only one statement that starts with a reading word.
fn sql_reads(body: &str, sub: &str) -> bool {
    if sub == "async" && body.trim().is_empty() { return true; }
    let Ok(v) = serde_json::from_str::<serde_json::Value>(body) else { return false };
    let Some(o) = v.as_object() else { return false };
    let Some(q) = o.get("query").and_then(|q| q.as_str()) else { return o.contains_key("cursor") };
    let q = q.trim().trim_end_matches(';').trim_start();
    if sub == "_ppl" { return ppl_reads(q); }
    if q.contains(';') || q.contains("/*") || q.contains("--") { return false; }
    let w = q.split(|c: char| !c.is_ascii_alphabetic()).next().unwrap_or("").to_ascii_lowercase();
    ["select", "show", "describe", "desc", "explain", "with"].contains(&w.as_str())
}

fn bulk_deletes(body: &str) -> bool {
    body.lines().any(|l| serde_json::from_str::<serde_json::Value>(l).ok()
        .and_then(|v| v.as_object().map(|o| o.len() == 1 && o.contains_key("delete"))).unwrap_or(false))
}

/// `*` only. Used for the index allow-list.
pub fn glob(pattern: &str, text: &str) -> bool {
    let parts: Vec<&str> = pattern.split('*').collect();
    if parts.len() == 1 { return pattern == text; }
    let Some(mut t) = text.strip_prefix(parts[0]) else { return false };
    for p in &parts[1..parts.len() - 1] {
        match t.find(p) { Some(i) => t = &t[i + p.len()..], None => return false }
    }
    t.ends_with(parts[parts.len() - 1])
}

/// Is an index expression inside the allow-list? An empty list allows every plain name.
pub fn index_allowed(expr: &str, allow: &[String]) -> Result<(), String> {
    if expr.is_empty() { return Err("Name an index.".into()); }
    for part in expr.split(',') {
        let bad = part.is_empty() || part.starts_with(['-', '_', '+', '<']) || part == "." || part == ".."
            || part.chars().any(|c| c.is_whitespace() || c.is_control() || "/\\:?#%\"<>|&=".contains(c));
        if bad { return Err(format!("“{part}” can’t be used as an index here.")); }
        if !allow.is_empty() && !allow.iter().any(|a| glob(a, part)) { return Err(format!("“{part}” is outside the indices AI may use.")); }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use Class::*;
    fn c(m: &str, p: &str) -> Class { classify(m, p, "").unwrap() }

    #[test] fn reads() {
        for (m, p) in [("GET", "/"), ("GET", "/logs"), ("HEAD", "/logs"), ("POST", "/logs/_search"), ("GET", "/_search?q=a"), ("POST", "/_msearch"),
            ("POST", "/logs/_count"), ("GET", "/_cat/indices?v"), ("GET", "/logs/_doc/1"), ("POST", "/_query"), ("POST", "/_async_search"),
            ("GET", "/_cluster/health"), ("POST", "/_cluster/allocation/explain"), ("POST", "/_index_template/_simulate/x"), ("GET", "/_all/_mapping"),
            ("GET", "/_security/_authenticate"), ("POST", "/a/_pit?keep_alive=1m")] { assert_eq!(c(m, p), Read, "{m} {p}"); }
    }
    #[test] fn method_is_not_the_judge() {
        assert_eq!(c("POST", "/logs/_delete_by_query"), Destructive);
        assert_eq!(c("POST", "/logs/_update_by_query"), Destructive);
        assert_eq!(c("GET", "/_refresh"), Write);
        assert_eq!(c("POST", "/logs/_close"), Destructive);
        assert_eq!(c("POST", "/_snapshot/r/s/_restore"), Destructive);
        assert_eq!(c("DELETE", "/logs"), Destructive);
        assert_eq!(c("DELETE", "/_all"), Destructive);
        assert_eq!(c("DELETE", "/*"), Destructive);
        assert_eq!(c("DELETE", "/logs/_doc/1"), Destructive);
        assert_eq!(c("PUT", "/logs"), Admin);
        assert_eq!(c("POST", "/logs/_doc"), Write);
        assert_eq!(c("PUT", "/_cluster/settings"), Admin);
    }
    #[test] fn unknown_stays_unknown() {
        for (m, p) in [("POST", "/_security/user/x"), ("POST", "/_security/api_key"), ("POST", "/_new_api"), ("POST", "/logs/type/1"), ("PUT", "/logs/type/1"),
            ("POST", "/_ml/x"), ("DELETE", "/_security/role/x"), ("PUT", "/_search"), ("GET", "/a/b/_search")] { assert_eq!(c(m, p), Unknown, "{m} {p}"); }
    }
    #[test] fn bulk_and_sql_look_inside() {
        assert_eq!(classify("POST", "/_bulk", "{\"index\":{\"_index\":\"a\"}}\n{\"delete\":1,\"x\":2}\n").unwrap(), Write);
        assert_eq!(classify("POST", "/_bulk", "{\"delete\":{\"_index\":\"a\",\"_id\":\"1\"}}\n").unwrap(), Destructive);
        let sql = |q: &str| classify("POST", "/_plugins/_sql", &serde_json::json!({ "query": q }).to_string()).unwrap();
        assert_eq!(sql("SELECT * FROM a"), Read);
        for q in ["DELETE FROM a", "select 1; delete from a", "/* x */ delete from a", ""] { assert_eq!(sql(q), Unknown, "{q}"); }
    }
    #[test] fn writes_in_disguise() {
        assert_eq!(classify("POST", "/_scripts/_simulate_x", "{}").unwrap(), Admin);
        assert_eq!(classify("POST", "/_aliases", r#"{"actions":[{"remove_index":{"index":"a"}}]}"#).unwrap(), Destructive);
        assert_eq!(classify("POST", "/a/_update/1", r#"{"script":"ctx.op='delete'"}"#).unwrap(), Destructive);
        assert_eq!(c("POST", "/_query/async/x/stop"), Write);
        let ppl = |q: &str| classify("POST", "/_plugins/_ppl", &serde_json::json!({ "query": q }).to_string()).unwrap();
        assert_eq!(ppl("source=a | head 1"), Read); assert_eq!(ppl("source=a | ml action='train'"), Unknown);
        assert_eq!(c("GET", "/a/_doc/http:%2F%2Fx%2Fy%25"), Read); assert!(segments("/a/_doc/..%2Fx").is_err()); assert!(segments("/_search?q=http://x").is_ok());
    }
    #[test] fn odd_paths_are_refused() {
        for p in ["http://x/_search", "//x/y", "/a/../b", "/a/%2e%2e/b", "/a%2fb", "/a%252fb", "/a\\b", "/a#b", "/a b", "/a%0ab", "/a//b", "/a%zz"] {
            assert!(segments(p).is_err(), "{p}");
        }
        // encoding can't hide an endpoint
        assert_eq!(c("POST", "/logs/%5Fdelete_by_query"), Destructive);
    }
    #[test] fn allow_list() {
        let a = vec!["logs-*".to_string(), "orders".into()];
        for ok in ["logs-1", "logs-*", "orders", "orders,logs-2"] { assert!(index_allowed(ok, &a).is_ok(), "{ok}"); }
        for no in ["", "*", "log*", "logs-1,secret", "_all", "remote:logs-1", "-logs-1", "<logs-{now}>", "logs-1/_doc", "orders?x", "logs-%2a"] { assert!(index_allowed(no, &a).is_err(), "{no}"); }
        assert!(index_allowed("anything", &[]).is_ok());
    }
    #[test] fn globs() {
        assert!(glob("a*b", "axxb")); assert!(!glob("a*b", "axxc")); assert!(glob("*", "")); assert!(!glob("ab*ba", "aba"));
    }
}
