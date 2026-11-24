//! Plain findings from a few read-only calls. No AI involved.
use serde_json::{json, Value};

pub struct Facts<'a> { pub health: &'a Value, pub nodes: &'a Value, pub indices: &'a Value, pub explain: Option<&'a Value> }
fn num(v: &Value) -> f64 { v.as_f64().or_else(|| v.as_str().and_then(|s| s.parse().ok())).or_else(|| v.to_string().parse().ok()).unwrap_or(0.0) }
fn say(level: &str, title: String, why: &str) -> Value { json!({ "level": level, "title": title, "why": why }) }

pub fn findings(f: &Facts) -> Vec<Value> {
    let mut out = vec![];
    let h = f.health;
    match h["status"].as_str() {
        Some("red") => out.push(say("bad", "Some data is unavailable (red)".into(), "At least one primary shard isn’t assigned, so searches miss data and writes to it fail.")),
        Some("yellow") => out.push(say("warn", "Some copies are missing (yellow)".into(), "All data is available, but at least one replica isn’t assigned. On a single node that is normal: a replica can’t sit beside its primary.")),
        _ => {}
    }
    let un = num(&h["unassigned_shards"]);
    if un > 0.0 {
        let mut why = "Ask the cluster why with Explain allocation.".to_string();
        if let Some(e) = f.explain {
            let d = &e["node_allocation_decisions"];
            let reasons: Vec<&str> = d.as_array().into_iter().flatten().flat_map(|n| n["deciders"].as_array().into_iter().flatten()).filter_map(|x| x["explanation"].as_str()).collect();
            if let Some(r) = reasons.first() { why = format!("{} shard {}: {r}", e["index"].as_str().unwrap_or("?"), e["shard"]); }
        }
        out.push(say("warn", format!("{un} unassigned shards"), &why));
    }
    if num(&h["number_of_pending_tasks"]) > 20.0 { out.push(say("warn", format!("{} cluster tasks are waiting", num(&h["number_of_pending_tasks"])), "The elected master is behind. Frequent mapping changes or too many shards are common causes.")); }
    for (_, n) in f.nodes["nodes"].as_object().into_iter().flatten() {
        let name = n["name"].as_str().unwrap_or("node");
        let heap = num(&n["jvm"]["mem"]["heap_used_percent"]);
        if heap >= 85.0 { out.push(say(if heap >= 95.0 { "bad" } else { "warn" }, format!("{name}: heap {heap:.0}% used"), "Long garbage-collection pauses and rejected requests follow. Look at big aggregations, field data and shard count.")); }
        let (t, a) = (num(&n["fs"]["total"]["total_in_bytes"]), num(&n["fs"]["total"]["available_in_bytes"]));
        if t > 0.0 {
            let used = 100.0 * (1.0 - a / t);
            // server defaults; a cluster can set its own
            if used >= 95.0 { out.push(say("bad", format!("{name}: disk {used:.0}% full"), "At 95% (the usual flood stage) indices on this node become read-only.")); }
            else if used >= 85.0 { out.push(say("warn", format!("{name}: disk {used:.0}% full"), "At 85% (the usual low mark) no new replicas are placed here; at 90% shards start moving away.")); }
        }
        for pool in ["search", "write"] {
            let r = num(&n["thread_pool"][pool]["rejected"]);
            if r > 0.0 { out.push(say("warn", format!("{name}: {r} {pool} requests rejected since start"), "The queue was full at some point. The count never goes down until the node restarts.")); }
        }
        for (b, x) in n["breakers"].as_object().into_iter().flatten() {
            let r = num(&x["tripped"]);
            if r > 0.0 { out.push(say("warn", format!("{name}: {b} breaker tripped {r} times"), "Requests were stopped to protect memory. A large aggregation or response is the usual cause.")); }
        }
    }
    let mut small = 0;
    for i in f.indices.as_array().into_iter().flatten() {
        let name = i["index"].as_str().unwrap_or("");
        if name.starts_with('.') { continue; }
        let (pri, size) = (num(&i["pri"]), num(&i["pri.store.size"]));
        if pri > 0.0 && size / pri > 50e9 { out.push(say("warn", format!("{name}: shards average {:.0} GB", size / pri / 1e9), "Shards above about 50 GB recover and move slowly. Roll over sooner or use more primaries.")); }
        if pri >= 5.0 && size / pri < 1e9 { small += 1; }
    }
    if small > 0 { out.push(say("info", format!("{small} indices have many small shards"), "Five or more primaries under 1 GB each cost memory without helping.")); }
    let v: std::collections::BTreeSet<&str> = f.nodes["nodes"].as_object().into_iter().flatten().filter_map(|(_, n)| n["version"].as_str()).collect();
    if v.len() > 1 { out.push(say("warn", format!("Nodes run different versions: {}", v.into_iter().collect::<Vec<_>>().join(", ")), "Finish the upgrade: replicas can’t move from newer to older nodes.")); }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn finds_the_usual_troubles() {
        let h = json!({"status":"red","unassigned_shards":2});
        let n = json!({"nodes":{"a":{"name":"n1","jvm":{"mem":{"heap_used_percent":96}},"fs":{"total":{"total_in_bytes":100,"available_in_bytes":3}},"thread_pool":{"write":{"rejected":4}},"breakers":{"parent":{"tripped":1}}}}});
        let i = json!([{"index":"big","pri":"1","pri.store.size":"60000000000"},{"index":".sys","pri":"1","pri.store.size":"90000000000"}]);
        let f = findings(&Facts { health: &h, nodes: &n, indices: &i, explain: None });
        let t: Vec<_> = f.iter().map(|x| x["title"].as_str().unwrap()).collect();
        for want in ["red", "2 unassigned", "heap 96%", "disk 97%", "4 write", "parent breaker", "big: shards"] { assert!(t.iter().any(|x| x.contains(want)), "{want}: {t:?}"); }
        assert!(!t.iter().any(|x| x.contains(".sys")));
    }
    #[test] fn quiet_when_fine() { assert!(findings(&Facts { health: &json!({"status":"green"}), nodes: &json!({"nodes":{}}), indices: &json!([]), explain: None }).is_empty()); }
}
