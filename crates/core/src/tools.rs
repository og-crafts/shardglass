//! The tools AI gets, for MCP clients and the built-in assistant alike. Typed on purpose: there is no raw request.
use crate::{app::App, diagnose, gate, privacy, store::{Access, Cluster, Env}};
use serde_json::{json, Map, Value};

const MAX_TEXT: usize = 60_000;

fn tool(name: &str, about: &str, props: Value, required: &[&str]) -> Value {
    let mut p = Map::new();
    p.insert("cluster".into(), json!({ "type": "string", "description": "Cluster name, from list_clusters." }));
    for (k, v) in props.as_object().unwrap() { p.insert(k.clone(), v.clone()); }
    let mut r = vec!["cluster"]; r.extend(required);
    json!({ "name": name, "description": about, "inputSchema": { "type": "object", "properties": p, "required": r, "additionalProperties": false } })
}
pub fn list() -> Vec<Value> {
    let s = json!({ "type": "string" }); let n = json!({ "type": "integer" }); let o = json!({ "type": "object" });
    let seq = json!({ "index": s, "id": s, "seq_no": n, "primary_term": n });
    let mut seq_doc = seq.clone(); seq_doc["doc"] = o.clone();
    vec![
        json!({ "name": "list_clusters", "description": "The clusters the person lets AI use, with their environment and what is allowed.", "inputSchema": { "type": "object", "properties": {}, "additionalProperties": false } }),
        tool("cluster_health", "Version, health and node summary.", json!({}), &[]),
        tool("diagnose", "Finds common problems: unassigned shards, heap, disk, rejections, breakers, shard sizes.", json!({}), &[]),
        tool("list_indices", "Indices with health, documents, size and shards.", json!({}), &[]),
        tool("get_mapping", "Fields and types of an index, and its settings.", json!({ "index": s }), &["index"]),
        tool("explain_allocation", "Why a shard is where it is, or why it isn't assigned.", json!({ "index": s, "shard": n, "primary": { "type": "boolean" } }), &["index", "shard", "primary"]),
        tool("search", "Runs a Query DSL search. At most 50 documents; use aggregations for totals.", json!({ "index": s, "body": o }), &["index", "body"]),
        tool("validate_query", "Checks a query without running it.", json!({ "index": s, "query": o }), &["index", "query"]),
        tool("run_esql", "Runs ES|QL (Elasticsearch 8.11 or newer) or PPL (OpenSearch). Add a LIMIT. Not offered on clusters with an index list or hidden fields.", json!({ "query": s }), &["query"]),
        tool("get_document", "One document with its seq_no and primary_term.", json!({ "index": s, "id": s }), &["index", "id"]),
        tool("create_document", "Adds a document. The person approves it in Shardglass first.", json!({ "index": s, "id": s, "doc": o }), &["index", "doc"]),
        tool("update_document", "Changes fields of a document (partial doc). Needs seq_no and primary_term from get_document. Approved by the person first.", seq_doc, &["index", "id", "doc", "seq_no", "primary_term"]),
        tool("delete_document", "Deletes one document. Needs seq_no and primary_term. Approved by the person first.", seq, &["index", "id", "seq_no", "primary_term"]),
        tool("create_index", "Creates an index with mappings and settings. Approved by the person first.", json!({ "index": s, "mappings": o, "settings": o }), &["index"]),
        tool("update_alias", "Adds or removes one alias. Approved by the person first.", json!({ "action": { "type": "string", "enum": ["add", "remove"] }, "index": s, "alias": s }), &["action", "index", "alias"]),
    ]
}

pub fn encode(s: &str) -> String { s.bytes().map(|b| if b.is_ascii_alphanumeric() || b"-._~".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") }).collect() }

fn text<'a>(a: &'a Value, k: &str) -> Result<&'a str, String> { a.get(k).and_then(Value::as_str).filter(|s| !s.is_empty()).ok_or(format!("“{k}” is missing.")) }
fn int(a: &Value, k: &str) -> Result<i64, String> { a.get(k).and_then(Value::as_i64).filter(|n| *n >= 0).ok_or(format!("“{k}” should be a number.")) }
fn obj(a: &Value, k: &str) -> Result<Value, String> { a.get(k).filter(|v| v.is_object()).cloned().ok_or(format!("“{k}” should be an object.")) }
fn no_placeholders(v: &Value) -> Result<(), String> {
    let s = v.to_string();
    if ["\"<hidden>\"", "\"<text>\"", "\"<number>\"", "\"<boolean>\""].iter().any(|p| s.contains(p)) { return Err("The document has a placeholder for a hidden value. Send only the fields you change.".into()); }
    Ok(())
}
fn one(index: &str, allow: &[String]) -> Result<(), String> {
    gate::index_allowed(index, allow)?;
    if index.contains(['*', ',']) || index.starts_with('.') { return Err("Changes need one plain index name.".into()); }
    Ok(())
}

impl App {
    /// `only`: the cluster a chat is bound to. `who` is shown in approvals and the log.
    pub async fn ai_tool(&self, who: &str, only: Option<&str>, name: &str, args: &Value) -> Result<String, String> {
        let out = self.ai_tool_inner(who, only, name, args).await;
        self.log(json!({ "who": who, "tool": name, "cluster": args.get("cluster"), "ok": out.is_ok(), "error": out.as_ref().err() }));
        out.map(|v| {
            let s = serde_json::to_string(&v).unwrap_or_default();
            if s.len() > MAX_TEXT { let mut i = MAX_TEXT; while !s.is_char_boundary(i) { i -= 1 } format!("{}… [cut: {} characters in all]", &s[..i], s.len()) } else { s }
        })
    }

    async fn ai_tool_inner(&self, who: &str, only: Option<&str>, name: &str, a: &Value) -> Result<Value, String> {
        if name == "list_clusters" {
            return Ok(self.clusters().iter().filter(|c| c.ai.access != Access::Off && only.is_none_or(|o| o == c.id))
                .map(|c| json!({ "name": c.name, "environment": c.env, "access": c.ai.access, "indices": if c.ai.allow.is_empty() { json!("all") } else { json!(c.ai.allow) }, "documentValues": c.ai.share_values, "hiddenFields": c.ai.mask })).collect());
        }
        if !list().iter().any(|t| t["name"] == name) { return Err(format!("There is no tool called {name}.")); }
        let want = text(a, "cluster")?;
        let found: Vec<Cluster> = self.clusters().into_iter().filter(|c| c.ai.access != Access::Off && c.name == want && only.is_none_or(|o| o == c.id)).collect();
        let c = match found.len() { 1 => found.into_iter().next().unwrap(), 0 => return Err(format!("AI isn’t allowed on a cluster called “{want}”.")), _ => return Err(format!("Several clusters are called “{want}”. Rename one.")) };
        let (allow, mask, share) = (&c.ai.allow, &c.ai.mask, c.ai.share_values);
        let index = |k: &str| -> Result<String, String> { let i = text(a, k)?; gate::index_allowed(i, allow)?; Ok(encode(i).replace("%2A", "*").replace("%2C", ",")) };
        let shown = |mut v: Value, mask: &[String]| { privacy::hide_fields(&mut v, mask); if share { v } else { privacy::shapes_only(&v) } };

        match name {
            "cluster_health" => {
                let root = self.ai_get(&c, "GET", "/", None).await?; let h = self.ai_get(&c, "GET", "/_cluster/health", None).await?;
                Ok(json!({ "version": root["version"]["number"], "distribution": root["version"].get("distribution").cloned().unwrap_or(json!("elasticsearch")), "health": h }))
            }
            "diagnose" => self.diagnose(&c, Some(allow)).await,
            "list_indices" => {
                let v = self.ai_get(&c, "GET", "/_cat/indices?format=json&bytes=b&expand_wildcards=open,closed", None).await?;
                Ok(v.as_array().into_iter().flatten().filter(|i| i["index"].as_str().is_some_and(|n| allow.is_empty() || gate::index_allowed(n, allow).is_ok())).cloned().collect())
            }
            "get_mapping" => {
                let i = index("index")?;
                // mapping metadata can hold default values; names and types are what is asked for
                let v = self.ai_get(&c, "GET", &format!("/{i}"), None).await?;
                Ok(Value::Object(v.as_object().into_iter().flatten().filter(|(n, _)| allow.is_empty() || gate::index_allowed(n, allow).is_ok()).map(|(n, x)| (n.clone(), json!({
                    "fields": privacy::field_types(&x["mappings"]["properties"]), "runtimeFields": x["mappings"]["runtime"].as_object().map(|r| r.keys().cloned().collect::<Vec<_>>()),
                    "shards": x["settings"]["index"]["number_of_shards"], "replicas": x["settings"]["index"]["number_of_replicas"], "refresh": x["settings"]["index"]["refresh_interval"] }))).collect()))
            }
            "explain_allocation" => {
                one(text(a, "index")?, allow)?;
                let b = json!({ "index": text(a, "index")?, "shard": int(a, "shard")?, "primary": a["primary"].as_bool().unwrap_or(true) });
                self.ai_get(&c, "POST", "/_cluster/allocation/explain", Some(b.to_string())).await
            }
            "search" => {
                let i = index("index")?; let mut b = obj(a, "body")?;
                let mask = &self.masks_for(&c, &i).await?;
                privacy::Rules { masks: mask, share }.search(&b)?;
                self.resolves_inside(&c, &i).await?;
                let size = b.get("size").and_then(Value::as_i64).unwrap_or(10).clamp(0, 50);
                b["size"] = json!(size); b["timeout"] = json!("15s");
                self.ai_get(&c, "POST", &format!("/{i}/_search"), Some(b.to_string())).await.map(|v| shown(v, mask))
            }
            "validate_query" => {
                let i = index("index")?; let b = json!({ "query": obj(a, "query")? });
                privacy::Rules { masks: &self.masks_for(&c, &i).await?, share }.query(&b["query"])?; self.resolves_inside(&c, &i).await?;
                let v = self.ai_get(&c, "POST", &format!("/{i}/_validate/query?explain={share}"), Some(b.to_string())).await?;
                Ok(if share { v } else { json!({ "valid": v["valid"] }) })
            }
            "run_esql" => {
                if !allow.is_empty() || !mask.is_empty() { return Err("This cluster limits indices or hides fields, so only search is offered.".into()); }
                // results can carry values as column names
                if !share { return Err("This cluster doesn’t share document values, so only search is offered.".into()); }
                let root = self.ai_get(&c, "GET", "/", None).await?;
                let (p, b) = if root["version"]["distribution"] == "opensearch" { ("/_plugins/_ppl", json!({ "query": text(a, "query")? })) } else { ("/_query", json!({ "query": text(a, "query")? })) };
                self.ai_get(&c, "POST", p, Some(b.to_string())).await
            }
            "get_document" => {
                one(text(a, "index")?, allow)?;
                let i = encode(text(a, "index")?); self.resolves_inside(&c, &i).await?; let mask = &self.masks_for(&c, &i).await?;
                let mut v = self.ai_get(&c, "GET", &format!("/{}/_doc/{}", encode(text(a, "index")?), encode_id(text(a, "id")?)?), None).await?;
                if !v.is_object() { return Err("The cluster’s answer wasn’t a document.".into()); }
                privacy::hide_fields(&mut v, mask);
                if !share { v["_source"] = privacy::shapes_only(&json!({ "hits": { "hits": [{ "_source": v["_source"] }] } }))["hits"]["hits"][0]["_source"].clone(); if let Some(o) = v.as_object_mut() { o.remove("fields"); } }
                Ok(v)
            }
            _ => {
                if c.ai.access != Access::Write || c.read_only || c.env == Env::Prod { return Err("AI may only read on this cluster.".into()); }
                let (m, p, b) = match name {
                    "create_document" => {
                        let i = text(a, "index")?; one(i, allow)?; let d = obj(a, "doc")?; no_placeholders(&d)?;
                        match a.get("id").and_then(Value::as_str) { Some(id) => ("PUT", format!("/{}/_create/{}", encode(i), encode_id(id)?), d), None => ("POST", format!("/{}/_doc", encode(i)), d) }
                    }
                    "update_document" | "delete_document" => {
                        let i = text(a, "index")?; one(i, allow)?;
                        let tail = format!("{}?if_seq_no={}&if_primary_term={}", encode_id(text(a, "id")?)?, int(a, "seq_no")?, int(a, "primary_term")?);
                        if name == "delete_document" { ("DELETE", format!("/{}/_doc/{tail}", encode(i)), Value::Null) }
                        else { let d = obj(a, "doc")?; no_placeholders(&d)?; ("POST", format!("/{}/_update/{tail}", encode(i)), json!({ "doc": d })) }
                    }
                    "create_index" => {
                        let i = text(a, "index")?; one(i, allow)?;
                        ("PUT", format!("/{}", encode(i)), json!({ "mappings": a.get("mappings").cloned().unwrap_or(json!({})), "settings": a.get("settings").cloned().unwrap_or(json!({})) }))
                    }
                    "update_alias" => {
                        let (i, al) = (text(a, "index")?, text(a, "alias")?); one(i, allow)?; one(al, allow)?;
                        let act = match text(a, "action")? { "add" => "add", "remove" => "remove", _ => return Err("action is add or remove.".into()) };
                        ("POST", "/_aliases".into(), json!({ "actions": [{ act: { "index": i, "alias": al } }] }))
                    }
                    _ => return Err(format!("There is no tool called {name}.")),
                };
                let body = if b.is_null() { String::new() } else { b.to_string() };
                if gate::classify(m, &p, &body)? == gate::Class::Unknown { return Err("That change isn’t recognised, so it was refused.".into()); }
                if matches!(name, "create_document" | "update_document" | "delete_document") { self.resolves_inside(&c, &encode(text(a, "index")?)).await?; }
                self.approve(who, &c, m, &p, &body).await?;
                let r = self.raw(&c, m, &p, Some(&body)).await?;
                if r.status >= 400 { return Err(privacy::error_text(r.status, &r.body, share)); }
                let v: Value = serde_json::from_str(&r.body).unwrap_or(Value::Null);
                Ok(json!({ "done": true, "result": v.get("result"), "id": v.get("_id"), "seq_no": v.get("_seq_no"), "primary_term": v.get("_primary_term"), "acknowledged": v.get("acknowledged") }))
            }
        }
    }

    /// Only ever sends what the gate calls a read.
    async fn ai_get(&self, c: &Cluster, m: &str, p: &str, body: Option<String>) -> Result<Value, String> {
        let b = body.unwrap_or_default();
        if gate::classify(m, p, &b)? != gate::Class::Read { return Err("That isn’t a read, so it was refused.".into()); }
        let r = self.raw(c, m, p, Some(&b)).await?;
        if r.status >= 400 { return Err(privacy::error_text(r.status, &r.body, c.ai.share_values)); }
        if r.truncated { return Err("The answer is too large. Ask for less.".into()); }
        serde_json::from_str(&r.body).map_err(|_| "The cluster’s answer wasn’t JSON.".into())
    }

    async fn masks_for(&self, c: &Cluster, index: &str) -> Result<Vec<String>, String> {
        if c.ai.mask.is_empty() { return Ok(vec![]); }
        Ok(privacy::all_masks(&self.ai_get(c, "GET", &format!("/{index}/_mapping"), None).await?, &c.ai.mask))
    }
    /// An alias inside the list may point at an index outside it.
    async fn resolves_inside(&self, c: &Cluster, index: &str) -> Result<(), String> {
        let allow = &c.ai.allow;
        if allow.is_empty() { return Ok(()); }
        let v = self.ai_get(c, "GET", &format!("/_resolve/index/{index}"), None).await?;
        let ok = |n: &Value| n.as_str().is_some_and(|n| gate::index_allowed(n, allow).is_ok());
        let fine = v["indices"].as_array().is_some_and(|a| a.iter().all(|i| ok(&i["name"])))
            && v["data_streams"].as_array().into_iter().flatten().all(|d| ok(&d["name"]))
            && v["aliases"].as_array().into_iter().flatten().all(|x| match &x["indices"] { Value::Array(a) => a.iter().all(ok), one => ok(one) });
        if fine { Ok(()) } else { Err("That name leads to an index outside the ones AI may use.".into()) }
    }

    pub async fn diagnose(&self, c: &Cluster, allow: Option<&[String]>) -> Result<Value, String> {
        let get = |p: &'static str| async move {
            let r = self.raw(c, "GET", p, None).await?;
            if r.status >= 400 { return Err(format!("{} answered {}", p.split('?').next().unwrap_or(p), r.status)) }
            serde_json::from_str::<Value>(&r.body).map_err(|_| format!("{p}: not JSON"))
        };
        let (h, n, vs, i) = tokio::join!(get("/_cluster/health"), get("/_nodes/stats/jvm,fs,thread_pool,breaker"), get("/_nodes/http?filter_path=nodes.*.version"), get("/_cat/indices?format=json&bytes=b&expand_wildcards=open"));
        let mut skipped: Vec<String> = [&h, &n, &vs, &i].iter().filter_map(|r| r.as_ref().err().cloned()).collect();
        let (h, mut n, i) = (h.unwrap_or(Value::Null), n.unwrap_or(json!({})), i.unwrap_or(json!([])));
        if let Ok(vs) = vs { for (id, x) in vs["nodes"].as_object().into_iter().flatten() { if n["nodes"][id].is_object() { n["nodes"][id]["version"] = x["version"].clone(); } } }
        let ok = |name: &str| allow.is_none_or(|a| a.is_empty() || gate::index_allowed(name, a).is_ok());
        let i: Value = i.as_array().into_iter().flatten().filter(|x| ok(x["index"].as_str().unwrap_or(""))).cloned().collect();
        let mut ex = None;
        if h["unassigned_shards"].as_i64().unwrap_or(0) > 0 {
            match get("/_cluster/allocation/explain").await { Ok(v) if ok(v["index"].as_str().unwrap_or("")) => ex = Some(v), Ok(_) => {}, Err(e) => skipped.push(e) }
        }
        Ok(json!({ "findings": diagnose::findings(&diagnose::Facts { health: &h, nodes: &n, indices: &i, explain: ex.as_ref() }), "notChecked": skipped }))
    }
}

fn encode_id(id: &str) -> Result<String, String> {
    if id == "." || id == ".." || id.chars().any(|c| c.is_control() || "/\\%".contains(c)) { return Err("That document id can’t be used here.".into()); }
    Ok(encode(id))
}
