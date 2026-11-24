//! What AI gets to see of a response.
use serde_json::{json, Value};

const HIDDEN: &str = "<hidden>";

/// Does a field name match a mask? A mask covers the field, its sub-fields and the same name deeper down.
fn masked(name: &str, masks: &[String]) -> bool {
    masks.iter().any(|m| {
        let (n, m): (Vec<&str>, Vec<&str>) = (name.split('.').collect(), m.split('.').collect());
        n.windows(m.len()).any(|w| w.iter().zip(&m).all(|(a, b)| crate::gate::glob(&b.to_lowercase(), &a.to_lowercase())))
    })
}

pub fn hide_fields(v: &mut Value, masks: &[String]) { if !masks.is_empty() { walk(v, "", masks) } }

fn walk(v: &mut Value, path: &str, masks: &[String]) {
    match v {
        Value::Object(o) => for (k, x) in o.iter_mut() {
            let p = if path.is_empty() { k.clone() } else { format!("{path}.{k}") };
            if masked(&p, masks) && !is_mapping(x) { *x = json!(HIDDEN) } else { walk(x, &p, masks) }
        },
        Value::Array(a) => for x in a { walk(x, path, masks) },
        _ => {}
    }
}
/// A mapping entry ({"type": "keyword"}) names a field but holds none of its values.
fn is_mapping(v: &Value) -> bool {
    v.as_object().is_some_and(|o| o.keys().all(|k| ["type", "fields", "properties", "ignore_above", "index", "doc_values", "format", "analyzer"].contains(&k.as_str())) && o.contains_key("type") && o.get("type").is_some_and(|t| t.is_string()))
}

/// With masks on, a search may not name a masked field (a filter or aggregation would give its values away),
/// nor compute fields.
pub fn check_search(body: &Value, masks: &[String]) -> Result<(), String> {
    if masks.is_empty() { return Ok(()) }
    fn scan(v: &Value, masks: &[String]) -> Result<(), String> {
        match v {
            Value::Object(o) => for (k, x) in o {
                if ["script", "script_fields", "runtime_mappings", "query_string", "simple_query_string", "suggest", "explain", "more_like_this"].contains(&k.as_str()) {
                    return Err(format!("“{k}” can’t be used while this cluster hides fields."));
                }
                if masked(k, masks) { return Err(format!("“{k}” is hidden on this cluster.")); }
                // multi_match and others accept patterns that could reach a hidden field
                if ["fields", "field", "default_field"].contains(&k.as_str()) && x.to_string().contains('*') { return Err("Field patterns can’t be used while this cluster hides fields.".into()); }
                scan(x, masks)?
            },
            Value::Array(a) => for x in a { scan(x, masks)? },
            Value::String(s) => if masked(s.split('^').next().unwrap_or(s), masks) { return Err(format!("“{s}” is hidden on this cluster.")); },
            _ => {}
        }
        Ok(())
    }
    if body.to_string().contains("\"multi_match\"") && !body.to_string().contains("\"fields\"") { return Err("Name the fields to search while this cluster hides fields.".into()); }
    scan(body, masks)
}

/// Lookups inside a query that read another index.
pub fn check_lookups(body: &Value, allow: &[String]) -> Result<(), String> {
    match body {
        Value::Object(o) => for (k, x) in o {
            if ["index", "_index", "indices"].contains(&k.as_str()) {
                let names: Vec<&str> = match x { Value::String(s) => vec![s], Value::Array(a) => a.iter().filter_map(|v| v.as_str()).collect(), _ => vec![] };
                for n in names { if !allow.is_empty() { crate::gate::index_allowed(n, allow)? } }
            }
            if k == "pit" { return Err("Point-in-time searches aren’t offered here.".into()); }
            check_lookups(x, allow)?
        },
        Value::Array(a) => for x in a { check_lookups(x, allow)? },
        _ => {}
    }
    Ok(())
}

fn shape(v: &Value) -> Value {
    match v {
        Value::Object(o) => Value::Object(o.iter().map(|(k, x)| (k.clone(), shape(x))).collect()),
        Value::Array(a) => Value::Array(a.first().map(shape).into_iter().collect()),
        Value::String(_) => json!("<text>"), Value::Number(_) => json!("<number>"), Value::Bool(_) => json!("<boolean>"), Value::Null => Value::Null,
    }
}

/// A search answer without document values: counts, names and the form of documents only.
pub fn shapes_only(v: &Value) -> Value {
    let Some(o) = v.as_object() else { return shape(v) };
    let mut out = serde_json::Map::new();
    for (k, x) in o {
        match k.as_str() {
            "took" | "timed_out" | "_shards" | "count" => { out.insert(k.clone(), if k == "_shards" { shards(x) } else { x.clone() }); }
            "hits" => {
                let mut h = serde_json::Map::new();
                if let Some(t) = x.get("total") { h.insert("total".into(), t.clone()); }
                if let Some(a) = x.get("hits").and_then(|a| a.as_array()) {
                    h.insert("hits".into(), a.iter().map(|d| json!({ "_index": d.get("_index"), "_source": d.get("_source").map(shape), "fields": d.get("fields").map(shape) })).collect());
                }
                out.insert(k.clone(), Value::Object(h));
            }
            "aggregations" => { out.insert(k.clone(), aggs(x)); }
            "columns" | "schema" => { out.insert(k.clone(), x.clone()); }
            "values" | "rows" | "datarows" => { out.insert("rows_returned".into(), json!(x.as_array().map_or(0, |a| a.len()))); }
            _ => {}
        }
    }
    out.insert("note".into(), json!("Values are hidden: this cluster doesn't share document values with AI."));
    Value::Object(out)
}
fn shards(x: &Value) -> Value { json!({ "total": x.get("total"), "successful": x.get("successful"), "failed": x.get("failed") }) }
fn aggs(v: &Value) -> Value {
    match v {
        // doc_count is a count; every other leaf (keys, min, max, top hits) is a value
        Value::Object(o) => Value::Object(o.iter().map(|(k, x)| (k.clone(), if k == "doc_count" { x.clone() } else { aggs(x) })).collect()),
        Value::Array(a) => Value::Array(a.iter().map(aggs).collect()),
        other => shape(other),
    }
}

/// An error an AI may read. Server errors quote document values, so only the kind is kept unless values are shared.
pub fn error_text(status: u16, body: &str, share: bool) -> String {
    let v: Value = serde_json::from_str(body).unwrap_or(Value::Null);
    let e = v.get("error");
    let kind = e.and_then(|e| e.get("type")).and_then(|t| t.as_str()).unwrap_or("error");
    let mut s = format!("The cluster answered {status} ({kind}).");
    if share { if let Some(r) = e.and_then(|e| e.get("root_cause")).and_then(|r| r.get(0)).and_then(|r| r.get("reason")).and_then(|r| r.as_str()).or(e.and_then(|e| e.get("reason")).and_then(|r| r.as_str())) { s.push(' '); s.push_str(&r.chars().take(600).collect::<String>()); } }
    s
}

#[cfg(test)]
mod tests {
    use super::*;
    fn m() -> Vec<String> { vec!["email".into(), "card.number".into()] }
    #[test] fn masks_everywhere_a_value_hides() {
        let mut v = json!({"hits":{"hits":[{"_source":{"user":{"email":"PLANT"},"card":{"number":"PLANT","kind":"visa"}},"fields":{"user.email.keyword":["PLANT"]},"highlight":{"email":["PLANT"]}}]}});
        hide_fields(&mut v, &m());
        assert!(!v.to_string().contains("PLANT"), "{v}"); assert!(v.to_string().contains("visa"));
    }
    #[test] fn masked_names_cant_be_probed() {
        for b in [json!({"query":{"term":{"email":"x"}}}), json!({"aggs":{"a":{"terms":{"field":"user.email.keyword"}}}}), json!({"sort":["email"]}), json!({"sort":[{"email":"asc"}]}),
            json!({"script_fields":{}}), json!({"runtime_mappings":{"x":{}}}), json!({"query":{"query_string":{"query":"email:x"}}}), json!({"query":{"multi_match":{"query":"x","fields":["em*"]}}}),
            json!({"query":{"multi_match":{"query":"x"}}}), json!({"query":{"multi_match":{"query":"x","fields":["email^2"]}}}), json!({"query":{"term":{"EMAIL":"x"}}})] {
            assert!(check_search(&b, &m()).is_err(), "{b}");
        }
        assert!(check_search(&json!({"query":{"term":{"city":"x"}}}), &m()).is_ok());
    }
    #[test] fn lookups_stay_inside() {
        let a = vec!["logs-*".to_string()];
        assert!(check_lookups(&json!({"query":{"terms":{"id":{"index":"secret","id":"1","path":"p"}}}}), &a).is_err());
        assert!(check_lookups(&json!({"query":{"terms":{"id":{"index":"logs-1","id":"1","path":"p"}}}}), &a).is_ok());
        assert!(check_lookups(&json!({"pit":{"id":"x"}}), &a).is_err());
    }
    #[test] fn shapes_hold_no_values() {
        let v = json!({"took":3,"hits":{"total":{"value":9},"max_score":1,"hits":[{"_index":"a","_id":"PLANT","_source":{"n":77123,"t":"PLANT","l":["PLANT","PLANT"]},"sort":["PLANT"],"highlight":{"t":["PLANT"]}}]},
            "aggregations":{"g":{"buckets":[{"key":"PLANT","doc_count":4,"top":{"hits":{"hits":[{"_source":{"t":"PLANT"}}]}},"max":{"value":77123}}]}},"suggest":{"x":"PLANT"},"profile":{"q":"PLANT"},"_shards":{"total":1,"failures":["PLANT"]},
            "columns":[{"name":"a"}],"values":[["PLANT"]]});
        let s = shapes_only(&v).to_string();
        assert!(!s.contains("PLANT") && !s.contains("77123"), "{s}"); assert!(s.contains("\"doc_count\":4") && s.contains("\"value\":9"));
    }
    #[test] fn errors_keep_values_back() {
        let b = r#"{"error":{"type":"mapper_parsing_exception","reason":"Preview: 'PLANT'"}}"#;
        assert!(!error_text(400, b, false).contains("PLANT")); assert!(error_text(400, b, true).contains("PLANT"));
    }
}
