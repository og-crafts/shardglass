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

/// What a search by AI may hold. Everything is an allow-list: a construct not named here is refused, because an
/// unknown one could read another index, run a script or hand back a value under a name of its own.
pub struct Rules<'a> { pub masks: &'a [String], pub share: bool }
type R = Result<(), String>;
const QUERIES: &str = "match_all, match_none, bool, match, match_phrase, match_phrase_prefix, match_bool_prefix, multi_match, term, terms, range, prefix, wildcard, regexp, fuzzy, exists, ids, nested, constant_score, dis_max";
fn no<T>(what: &str) -> Result<T, String> { Err(format!("“{what}” isn’t offered here.")) }
fn each(v: &Value, mut f: impl FnMut(&Value) -> R) -> R { match v { Value::Array(a) => a.iter().try_for_each(f), x => f(x) } }
fn only(o: &serde_json::Map<String, Value>, ok: &[&str]) -> R { match o.keys().find(|k| !ok.contains(&k.as_str())) { Some(k) => no(k), None => Ok(()) } }
/// A value with nothing inside but plain parameters.
fn plain(v: &Value) -> R { match v { Value::Object(_) => no("a nested object"), Value::Array(a) => a.iter().try_for_each(plain), _ => Ok(()) } }

impl Rules<'_> {
    fn field(&self, f: &str) -> R {
        let f = f.split('^').next().unwrap_or(f);
        if f.contains('*') || f.is_empty() { return Err("Name each field; patterns aren’t offered.".into()); }
        if masked(f, self.masks) { return Err(format!("“{f}” is hidden on this cluster.")); }
        Ok(())
    }
    fn field_of(&self, o: &serde_json::Map<String, Value>) -> R { o.get("field").and_then(Value::as_str).ok_or("Name a field.".to_string()).and_then(|f| self.field(f)) }

    pub fn search(&self, b: &Value) -> R {
        let o = b.as_object().ok_or("The search should be an object.")?;
        for (k, v) in o {
            match k.as_str() {
                "query" | "post_filter" => self.query(v)?,
                "aggs" | "aggregations" => self.aggs(v)?,
                "size" | "from" | "track_total_hits" | "min_score" => plain(v)?,
                "sort" => each(v, |x| match x {
                    Value::String(f) => self.field(f),
                    Value::Object(s) => s.iter().try_for_each(|(f, p)| { if f == "_script" || f == "_geo_distance" { return no(f) } self.field(f)?; match p { Value::Object(p) => { only(p, &["order", "mode", "missing", "unmapped_type", "format"])?; p.values().try_for_each(plain) } p => plain(p) } }),
                    _ => no("sort"),
                })?,
                "fields" | "docvalue_fields" => each(v, |x| match x { Value::String(_) => Ok(()), Value::Object(p) => { only(p, &["field", "format"])?; p.values().try_for_each(plain) } _ => no(k) })?,
                "_source" => match v { Value::Object(p) => { only(p, &["includes", "excludes"])?; p.values().try_for_each(plain)? } v => plain(v)? },
                "collapse" => { let p = v.as_object().ok_or("collapse should be an object.")?; only(p, &["field"])?; self.field_of(p)? }
                _ => return no(k),
            }
        }
        Ok(())
    }
    pub fn query(&self, q: &Value) -> R {
        let o = q.as_object().filter(|o| o.len() == 1).ok_or("A query is an object with one kind.")?;
        let (kind, v) = o.iter().next().unwrap();
        let p = v.as_object().ok_or("The query’s parameters should be an object.")?;
        match kind.as_str() {
            "match_all" | "match_none" => only(p, &["boost"]),
            "bool" => p.iter().try_for_each(|(k, v)| match k.as_str() { "must" | "filter" | "should" | "must_not" => each(v, |x| self.query(x)), "minimum_should_match" | "boost" => plain(v), _ => no(k) }),
            "constant_score" => { only(p, &["filter", "boost"])?; self.query(&p.get("filter").cloned().unwrap_or(Value::Null)) }
            "dis_max" => { only(p, &["queries", "tie_breaker", "boost"])?; each(p.get("queries").unwrap_or(&Value::Null), |x| self.query(x)) }
            "nested" => { only(p, &["path", "query", "score_mode", "ignore_unmapped"])?; self.query(p.get("query").unwrap_or(&Value::Null)) }
            "exists" => { only(p, &["field", "boost"])?; self.field_of(p) }
            "ids" => { only(p, &["values"])?; p.values().try_for_each(plain) }
            "multi_match" => {
                only(p, &["query", "fields", "type", "operator", "minimum_should_match", "fuzziness", "tie_breaker", "boost", "lenient"])?; p.values().try_for_each(plain)?;
                let f = p.get("fields").and_then(Value::as_array).filter(|f| !f.is_empty()).ok_or("Name the fields to search.")?;
                f.iter().try_for_each(|f| self.field(f.as_str().unwrap_or("")))
            }
            "match" | "match_phrase" | "match_phrase_prefix" | "match_bool_prefix" | "term" | "terms" | "range" | "prefix" | "wildcard" | "regexp" | "fuzzy" => p.iter().try_for_each(|(f, v)| {
                if f == "boost" { return plain(v) }
                self.field(f)?;
                match v {
                    // an object under terms reads another index
                    Value::Object(x) if kind != "terms" => x.values().try_for_each(plain),
                    Value::Object(_) => no("terms lookup"), v => plain(v) }
            }),
            k => Err(format!("The query kind “{k}” isn’t offered here. Use: {QUERIES}.")),
        }
    }
    fn aggs(&self, v: &Value) -> R {
        for (name, a) in v.as_object().ok_or("Aggregations should be an object.")? {
            if name.is_empty() || !name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-') || ["doc_count", "buckets", "hits", "key"].contains(&name.as_str()) { return Err(format!("“{name}” can’t be an aggregation’s name.")); }
            for (kind, p) in a.as_object().ok_or("An aggregation should be an object.")? {
                if kind == "aggs" || kind == "aggregations" { self.aggs(p)?; continue }
                if kind == "filter" { self.query(p)?; continue }
                let o = p.as_object().ok_or("An aggregation’s parameters should be an object.")?;
                match kind.as_str() {
                    "filters" => { only(o, &["filters"])?; o.get("filters").and_then(Value::as_object).ok_or("filters should be an object.")?.values().try_for_each(|q| self.query(q))? }
                    "nested" => { only(o, &["path"])?; plain(&p["path"])? }
                    "reverse_nested" => only(o, &[])?,
                    "terms" | "avg" | "sum" | "min" | "max" | "stats" | "extended_stats" | "value_count" | "cardinality" | "percentiles" | "date_histogram" | "histogram" | "range" | "date_range" | "missing" => {
                        only(o, &["field", "size", "order", "interval", "calendar_interval", "fixed_interval", "min_doc_count", "format", "time_zone", "offset", "missing", "percents", "ranges", "precision_threshold", "include", "exclude"])?;
                        self.field_of(o)?;
                        for (k, v) in o {
                            match k.as_str() {
                                "order" => each(v, |x| x.as_object().map_or(Ok(()), |x| x.values().try_for_each(plain)))?,
                                // a range's key is a name of the caller's, so it gives nothing away
                                "ranges" => each(v, |x| { let x = x.as_object().ok_or("A range should be an object.")?; only(x, &["from", "to", "key"])?; x.values().try_for_each(plain) })?,
                                _ => plain(v)?,
                            }
                        }
                    }
                    k => return no(k),
                }
            }
        }
        Ok(())
    }
}

/// Masks plus every other name the same values go by in this mapping: aliases, copy_to targets, flattened parents,
/// and fields the index computes with a script.
pub fn all_masks(mapping: &Value, masks: &[String]) -> Vec<String> {
    let mut out = masks.to_vec();
    if masks.is_empty() { return out }
    fn go(props: &Value, at: &str, masks: &[String], out: &mut Vec<String>) {
        for (n, f) in props.as_object().into_iter().flatten() {
            let p = if at.is_empty() { n.clone() } else { format!("{at}.{n}") };
            let hit = masked(&p, masks);
            if f["type"] == "alias" && f["path"].as_str().is_some_and(|x| masked(x, masks)) { out.push(p.clone()) }
            if hit { match &f["copy_to"] { Value::String(s) => out.push(s.clone()), Value::Array(a) => out.extend(a.iter().filter_map(|x| x.as_str().map(str::to_string))), _ => {} } }
            let parent = ["flattened", "flat_object"].iter().any(|t| f["type"] == *t);
            if parent && masks.iter().any(|m| m.starts_with(&format!("{p}.")) || !m.contains('.')) { out.push(p.clone()) }
            if f.get("script").is_some() { out.push(p.clone()) }
            go(&f["properties"], &p, masks, out);
        }
    }
    for _ in 0..3 { // an alias of a copy of a hidden field
        let now = out.clone();
        for (_, i) in mapping.as_object().into_iter().flatten() {
            let m = &i["mappings"];
            go(&m["properties"], "", &now, &mut out);
            out.extend(m["runtime"].as_object().into_iter().flatten().map(|(k, _)| k.clone()));
        }
        out.sort(); out.dedup();
    }
    out
}

/// Names and types of a mapping; nothing that can hold a value (null_value, constant values, _meta, scripts, synonyms).
pub fn field_types(props: &Value) -> Value {
    Value::Object(props.as_object().into_iter().flatten().map(|(n, f)| {
        let mut o = serde_json::Map::new();
        for k in ["type", "path", "analyzer", "format", "dims"] { if let Some(Value::String(_) | Value::Number(_)) = f.get(k) { o.insert(k.into(), f[k].clone()); } }
        for k in ["properties", "fields"] { if f[k].is_object() { o.insert(k.into(), field_types(&f[k])); } }
        (n.clone(), Value::Object(o))
    }).collect())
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
        Value::Object(o) => Value::Object(o.iter().map(|(k, x)| (k.clone(), if k == "doc_count" && x.is_number() { x.clone() } else { aggs(x) })).collect()),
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
    #[test] fn searches_are_an_allow_list() {
        let m = m(); let r = Rules { masks: &m, share: true };
        for b in [json!({"query":{"term":{"email":"x"}}}), json!({"query":{"term":{"EMAIL":"x"}}}), json!({"aggs":{"a":{"terms":{"field":"user.email.keyword"}}}}), json!({"sort":["email"]}), json!({"sort":[{"email":"asc"}]}), json!({"sort":[{"_script":{"script":"1"}}]}),
            json!({"script_fields":{}}), json!({"runtime_mappings":{"x":{}}}), json!({"query":{"query_string":{"query":"email:x"}}}), json!({"query":{"kql":{"query":"email:x"}}}), json!({"query":{"wrapper":{"query":"e30="}}}), json!({"query":{"script":{"script":"1"}}}),
            json!({"query":{"multi_match":{"query":"x","fields":["em*"]}}}), json!({"fields":["city"],"query":{"multi_match":{"query":"x"}}}), json!({"query":{"multi_match":{"query":"x","fields":["email^2"]}}}),
            json!({"query":{"terms":{"id":{"index":"secret","id":"1","path":"p"}}}}), json!({"query":{"geo_shape":{"l":{"indexed_shape":{"id":"1"}}}}}), json!({"query":{"terms_set":{"a":{"minimum_should_match_script":{}}}}}), json!({"query":{"bool":{"must":[{"more_like_this":{}}]}}}), json!({"query":{"nested":{"path":"a","query":{"match_all":{}},"inner_hits":{}}}}),
            json!({"aggs":{"doc_count":{"max":{"field":"a"}}}}), json!({"aggs":{"a":{"top_hits":{}}}}), json!({"aggs":{"a":{"scripted_metric":{"map_script":"x"}}}}), json!({"aggs":{"a":{"histogram":{"field":"s","interval":1,"keyed":true}}}}), json!({"aggs":{"a":{"terms":{"script":"x"}}}}), json!({"aggs":{"a":{"filter":{"term":{"email":"x"}}}}}), json!({"aggs":{"a":{"avg":{"field":"x"},"aggs":{"b":{"max":{"field":"email"}}}}}}),
            json!({"pit":{"id":"x"}}), json!({"suggest":{}}), json!({"highlight":{}}), json!({"collapse":{"field":"a","inner_hits":{}}}), json!({"query":{"term":{"a":1},"match_all":{}}})] { assert!(r.search(&b).is_err(), "{b}"); }
        for b in [json!({}), json!({"query":{"bool":{"filter":[{"range":{"@timestamp":{"gte":"now-1d"}}},{"terms":{"city":["a","b"]}}],"must":{"match":{"t":{"query":"x","operator":"and"}}}}},"sort":[{"@timestamp":{"order":"desc"}}],"size":5}),
            json!({"size":0,"aggs":{"d":{"date_histogram":{"field":"@timestamp","calendar_interval":"1d"},"aggs":{"c":{"terms":{"field":"city","order":{"_count":"desc"}}},"p":{"percentiles":{"field":"ms","percents":[50,99]}}}},"r":{"range":{"field":"ms","ranges":[{"to":10},{"from":10}]}}}})] { assert!(r.search(&b).is_ok(), "{b} {:?}", r.search(&b)); }
    }
    #[test] fn hidden_under_other_names() {
        let map = json!({"i":{"mappings":{"runtime":{"rt":{"type":"keyword"}},"properties":{"email":{"type":"keyword","copy_to":"everything"},"contact":{"type":"alias","path":"email"},"again":{"type":"alias","path":"everything"},"card":{"type":"flattened"},"city":{"type":"keyword"}}}}});
        let all = all_masks(&map, &m());
        for x in ["everything", "contact", "again", "card", "rt"] { assert!(all.iter().any(|a| a == x), "{x} {all:?}") }
        assert!(!all.iter().any(|a| a == "city"));
    }
    #[test] fn mapping_gives_types_only() {
        let t = field_types(&json!({"a":{"type":"constant_keyword","value":"PLANT"},"b":{"type":"integer","null_value":77,"meta":{"x":"PLANT"},"fields":{"c":{"type":"keyword"}}}})).to_string();
        assert!(!t.contains("PLANT") && !t.contains("77") && t.contains("constant_keyword") && t.contains("\"c\""), "{t}");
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
