//! The whole core against a stand-in server that records what it is sent.
use serde_json::{json, Value};
use shardglass_core::{mcp, store::{MemorySecrets, Secrets}, App};
use std::{sync::{Arc, Mutex}, time::Duration};
use tokio::{io::{AsyncReadExt, AsyncWriteExt}, net::TcpListener};

type Seen = Arc<Mutex<Vec<(String, String)>>>; // request head, body
async fn server(answer: impl Fn(&str, &str) -> (u16, Value) + Send + Sync + 'static) -> (String, Seen) {
    let l = TcpListener::bind("127.0.0.1:0").await.unwrap(); let at = format!("http://{}", l.local_addr().unwrap());
    let seen: Seen = Default::default(); let (s2, answer) = (seen.clone(), Arc::new(answer));
    tokio::spawn(async move { loop {
        let (mut s, _) = l.accept().await.unwrap(); let (seen, answer) = (s2.clone(), answer.clone());
        tokio::spawn(async move {
            let (mut b, mut t) = (vec![], [0u8; 65536]);
            let end = loop { let n = s.read(&mut t).await.unwrap_or(0); if n == 0 { return } b.extend_from_slice(&t[..n]); if let Some(i) = b.windows(4).position(|w| w == b"\r\n\r\n") { break i } };
            let head = String::from_utf8_lossy(&b[..end]).to_string();
            let len: usize = head.lines().find_map(|l| l.to_lowercase().strip_prefix("content-length:").map(|x| x.trim().parse().unwrap())).unwrap_or(0);
            while b.len() < end + 4 + len { let n = s.read(&mut t).await.unwrap_or(0); if n == 0 { return } b.extend_from_slice(&t[..n]) }
            let body = String::from_utf8_lossy(&b[end + 4..]).to_string();
            let line = head.lines().next().unwrap().to_string();
            seen.lock().unwrap().push((head, body.clone()));
            let (st, v) = answer(&line, &body); let o = v.to_string();
            let loc = if st == 302 { format!("Location: {}\r\n", v["to"].as_str().unwrap()) } else { String::new() };
            let _ = s.write_all(format!("HTTP/1.1 {st} X\r\n{loc}Content-Length: {}\r\nConnection: close\r\n\r\n{o}", o.len()).as_bytes()).await;
        });
    } });
    (at, seen)
}
fn es(line: &str, _b: &str) -> (u16, Value) {
    if line.contains("_resolve") { (200, json!({"indices":[{"name":"logs-1"}],"aliases":[],"data_streams":[]})) }
    else if line.contains("_mapping") { (200, json!({"logs-1":{"mappings":{"properties":{"email":{"type":"keyword"},"city":{"type":"keyword"}}}}})) }
    else if line.contains("_search") { (200, json!({"took":1,"hits":{"total":{"value":1},"hits":[{"_index":"logs-1","_id":"1","_source":{"email":"PLANT@x","city":"Pune"}}]}})) }
    else if line.contains("/_doc/") && line.starts_with("GET") { (200, json!({"_index":"logs-1","_id":"1","_seq_no":4,"_primary_term":1,"_source":{"email":"PLANT@x","city":"Pune"}})) }
    else if line.contains("_update") { (200, json!({"result":"updated","_id":"1"})) }
    else { (200, json!({"version":{"number":"9.2.0"},"cluster_name":"t"})) }
}
fn app(name: &str) -> Arc<App> { let d = std::env::temp_dir().join(format!("sg-{name}-{}", std::process::id())); let _ = std::fs::remove_dir_all(&d); App::new(d, Arc::new(MemorySecrets::default())) }
fn cluster(url: &str, env: &str, ai: Value) -> Value { json!({ "id": "", "name": "c", "url": url, "env": env, "auth": "basic", "username": "u", "ai": ai }) }
async fn add(a: &Arc<App>, c: Value) -> String { a.call("clusters.save", json!({ "cluster": c, "secret": { "password": "SECRETPW" } })).await.unwrap()["cluster"]["id"].as_str().unwrap().to_string() }
async fn tool(a: &Arc<App>, name: &str, args: Value) -> (bool, String) {
    let r = mcp::handle(a, json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/call", "params": { "name": name, "arguments": args } }).to_string().as_bytes()).await.unwrap();
    (r["result"]["isError"].as_bool().unwrap(), r["result"]["content"][0]["text"].as_str().unwrap().to_string())
}
async fn pending(a: &Arc<App>) -> Value { for _ in 0..100 { let l = a.call("approvals.list", Value::Null).await.unwrap(); if l.as_array().is_some_and(|x| !x.is_empty()) { return l[0].clone() } tokio::time::sleep(Duration::from_millis(20)).await } panic!("nothing to approve") }

#[tokio::test] async fn ai_is_off_until_allowed() {
    let (u, seen) = server(es).await; let a = app("off"); add(&a, cluster(&u, "dev", json!({}))).await;
    assert!(tool(&a, "search", json!({"cluster":"c","index":"x","body":{}})).await.0);
    assert_eq!(tool(&a, "list_clusters", json!({})).await.1, "[]"); assert!(seen.lock().unwrap().is_empty());
}
#[tokio::test] async fn values_and_masks_hold() {
    let (u, seen) = server(es).await; let a = app("mask");
    let id = add(&a, cluster(&u, "dev", json!({"access":"read","allow":["logs-*"],"mask":["email"],"shareValues":true}))).await;
    let (_, t) = tool(&a, "search", json!({"cluster":"c","index":"logs-1","body":{"size":9999}})).await;
    assert!(t.contains("Pune") && !t.contains("PLANT"), "{t}"); assert!(seen.lock().unwrap().last().unwrap().1.contains("\"size\":50"));
    for (i, b) in [("secret", json!({})), ("*", json!({})), ("logs-1", json!({"query":{"term":{"email":"x"}}})), ("logs-1", json!({"query":{"terms":{"a":{"index":"secret","id":"1","path":"p"}}}})), ("logs-1", json!({"pit":{"id":"x"}}))] {
        let n = seen.lock().unwrap().iter().filter(|s| s.0.contains("_search")).count(); assert!(tool(&a, "search", json!({"cluster":"c","index":i,"body":b})).await.0); assert_eq!(n, seen.lock().unwrap().iter().filter(|s| s.0.contains("_search")).count(), "nothing searched");
    }
    assert!(tool(&a, "run_esql", json!({"cluster":"c","query":"FROM secret"})).await.0);
    assert!(tool(&a, "delete_document", json!({"cluster":"c","index":"logs-1","id":"1","seq_no":1,"primary_term":1})).await.0);
    let mut c = a.call("clusters.list", Value::Null).await.unwrap()[0].clone(); c["ai"]["shareValues"] = json!(false); c["ai"]["mask"] = json!([]);
    a.call("clusters.save", json!({ "cluster": c, "secret": null })).await.unwrap(); let _ = id;
    for (n, x) in [("search", json!({"cluster":"c","index":"logs-1","body":{}})), ("get_document", json!({"cluster":"c","index":"logs-1","id":"1"}))] { let (e, t) = tool(&a, n, x).await; assert!(!e && !t.contains("PLANT") && !t.contains("Pune"), "{t}"); }
}
#[tokio::test] async fn changes_wait_for_the_person() {
    let (u, seen) = server(es).await; let a = app("appr"); add(&a, cluster(&u, "qa", json!({"access":"write","shareValues":true}))).await;
    let up = json!({"cluster":"c","index":"logs-1","id":"1","doc":{"city":"Goa"},"seq_no":4,"primary_term":1});
    for yes in [false, true] {
        let (a2, up2) = (a.clone(), up.clone()); let h = tokio::spawn(async move { tool(&a2, "update_document", up2).await });
        let p = pending(&a).await; assert!(seen.lock().unwrap().iter().all(|s| !s.0.contains("_update")) );
        assert!(p["path"].as_str().unwrap().contains("if_seq_no=4"));
        a.call("approvals.answer", json!({"id":p["id"],"yes":yes})).await.unwrap(); assert_eq!(h.await.unwrap().0, !yes);
        // once only
        assert!(a.call("approvals.answer", json!({"id":p["id"],"yes":true})).await.is_err());
    }
    assert_eq!(seen.lock().unwrap().iter().filter(|s| s.0.contains("_update")).count(), 1);
    // settings changed while waiting
    let (a2, up2) = (a.clone(), up.clone()); let h = tokio::spawn(async move { tool(&a2, "update_document", up2).await }); let p = pending(&a).await;
    let mut c = a.call("clusters.list", Value::Null).await.unwrap()[0].clone(); c["ai"]["access"] = json!("read"); a.call("clusters.save", json!({"cluster":c,"secret":null})).await.unwrap();
    a.call("approvals.answer", json!({"id":p["id"],"yes":true})).await.unwrap(); assert!(h.await.unwrap().0);
    assert!(tool(&a, "create_document", json!({"cluster":"c","index":"logs-1","doc":{"email":"<hidden>"}})).await.0);
}
#[tokio::test] async fn passwords_stay_put() {
    let (u, seen) = server(es).await; let (other, os) = server(es).await; let a = app("pw"); let id = add(&a, cluster(&u, "dev", json!({}))).await;
    a.call("overview", json!({"cluster":id})).await.unwrap(); assert!(seen.lock().unwrap()[0].0.to_lowercase().contains("authorization: basic"));
    let mut c = a.call("clusters.list", Value::Null).await.unwrap()[0].clone(); c["url"] = json!(other);
    assert!(a.call("clusters.save", json!({"cluster":c,"secret":null})).await.is_err());
    a.call("clusters.test", json!({"cluster":c,"secret":null})).await.unwrap();
    use base64_lite as b; assert!(os.lock().unwrap().iter().all(|s| !s.0.contains(&b("u:SECRETPW"))), "test sent the saved password to another server");
    let d = std::env::temp_dir().join(format!("sg-pw-{}", std::process::id())); for f in std::fs::read_dir(d).unwrap() { assert!(!std::fs::read_to_string(f.unwrap().path()).unwrap().contains("SECRETPW")); }
    assert!(!a.call("start", Value::Null).await.unwrap().to_string().contains("SECRETPW"));
}
fn base64_lite(s: &str) -> String { const T: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/"; s.as_bytes().chunks(3).map(|c| { let n = (c[0] as u32) << 16 | (*c.get(1).unwrap_or(&0) as u32) << 8 | *c.get(2).unwrap_or(&0) as u32; (0..4).map(|i| if i <= c.len() { T[(n >> (18 - 6 * i) & 63) as usize] as char } else { '=' }).collect::<String>() }).collect() }
#[tokio::test] async fn redirects_are_not_followed() {
    let (other, os) = server(es).await; let (u, _) = server(move |_, _| (302, json!({"to": other}))).await; let a = app("redir"); let id = add(&a, cluster(&u, "dev", json!({}))).await;
    assert!(a.call("overview", json!({"cluster":id})).await.is_err()); assert!(os.lock().unwrap().is_empty());
}
#[tokio::test] async fn people_confirm_destructive_requests() {
    let (u, seen) = server(es).await; let a = app("conf"); let id = add(&a, cluster(&u, "qa", json!({}))).await;
    let r = |c: Value| json!({"cluster":id,"method":"DELETE","path":"/logs","body":null,"confirm":c});
    for c in [Value::Null, json!("yes")] { assert!(a.call("request", r(c)).await.unwrap()["needsConfirm"].is_object()); }
    assert!(seen.lock().unwrap().is_empty()); assert_eq!(a.call("request", r(json!("c"))).await.unwrap()["status"], 200);
    assert!(a.call("clusters.save", json!({"cluster":cluster(&u,"prod",json!({"access":"write"})),"secret":null})).await.is_err());
}
#[tokio::test] async fn assistant_runs_tools_and_proposes() {
    let (u, _) = server(es).await;
    let (m, ms) = server(|_, b| { let v: Value = serde_json::from_str(b).unwrap(); let n = v["messages"].as_array().unwrap().len();
        (200, if n == 1 { json!({"stop_reason":"tool_use","content":[{"type":"thinking","thinking":"","signature":"SIG"},{"type":"tool_use","id":"t1","name":"search","input":{"index":"logs-1","body":{}}},{"type":"tool_use","id":"t2","name":"propose_query","input":{"language":"dsl","text":"{}"}}],"usage":{"output_tokens":5}}) }
        else { json!({"stop_reason":"end_turn","content":[{"type":"text","text":"Done"}],"usage":{"output_tokens":2}}) }) }).await;
    let a = app("ai"); let id = add(&a, cluster(&u, "dev", json!({"access":"read"}))).await; let mut ev = a.events.subscribe();
    let c = a.call("ai.save", json!({"connection":{"id":"","name":"m","kind":"anthropic","baseUrl":m,"model":"x"},"key":"AIKEY"})).await.unwrap()["connection"]["id"].clone();
    let chat = a.call("ai.new", json!({"cluster":id,"connection":c})).await.unwrap()["chat"].clone();
    a.call("ai.send", json!({"chat":chat,"text":"hi"})).await.unwrap();
    let s = ms.lock().unwrap().clone(); assert_eq!(s.len(), 2); let v: Value = serde_json::from_str(&s[1].1).unwrap();
    assert_eq!(v["messages"][1]["content"][0]["signature"], "SIG", "thinking goes back unchanged"); assert_eq!(v["messages"][2]["content"].as_array().unwrap().len(), 2);
    assert!(!s[1].1.contains("PLANT") && !s[1].1.contains("SECRETPW")); let mut got = String::new(); while let Ok(e) = ev.try_recv() { got += &e.to_string() } assert!(got.contains("\"query\"") && got.contains("Done"));
    // a model elsewhere needs consent for its host, and https
    let f = a.call("ai.save", json!({"connection":{"id":"","name":"f","kind":"openai","baseUrl":"https://models.example","model":"x"},"key":null})).await.unwrap()["connection"]["id"].clone();
    assert_eq!(a.call("ai.new", json!({"cluster":id,"connection":f})).await.unwrap()["needsConsent"], "models.example");
    assert!(a.call("ai.save", json!({"connection":{"id":"","name":"f","kind":"openai","baseUrl":"http://models.example","model":"x"},"key":null})).await.is_err());
}
#[tokio::test] async fn endpoint_over_the_wire() {
    let a = app("mcp"); let i = a.call("mcp.set", json!({"on":true,"port":0})).await.unwrap(); let (p, t) = (i["port"].as_u64().unwrap(), i["token"].as_str().unwrap().to_string());
    let h = reqwest::Client::builder().no_proxy().build().unwrap(); let go = |tok: String, o: bool| { let mut r = h.post(format!("http://127.0.0.1:{p}/mcp")).header("authorization", format!("Bearer {tok}")).body(r#"{"jsonrpc":"2.0","id":1,"method":"tools/list"}"#); if o { r = r.header("origin", "http://x") } r.send() };
    let r = go(t.clone(), false).await.unwrap(); assert_eq!(r.status(), 200); assert!(r.text().await.unwrap().contains("explain_allocation"));
    assert_eq!(go("x".into(), false).await.unwrap().status(), 401); assert_eq!(go(t.clone(), true).await.unwrap().status(), 403);
    a.call("mcp.set", json!({"on":false,"port":p})).await.unwrap(); assert!(go(t, false).await.is_err());
}
/// Set SHARDGLASS_LIVE=http://127.0.0.1:9200 to run against a throwaway cluster. It makes and deletes sg-live-test.
#[tokio::test] async fn live() {
    let Ok(u) = std::env::var("SHARDGLASS_LIVE") else { return }; let a = app("live");
    let id = a.call("clusters.save", json!({"cluster":{"id":"","name":"c","url":u,"env":"local","auth":"none","ai":{"access":"write","shareValues":true}},"secret":null})).await.unwrap()["cluster"]["id"].clone();
    let o = a.call("overview", json!({"cluster":id})).await.unwrap(); println!("{} {}", o["distribution"], o["version"]);
    let req = |m: &str, p: &str, b: &str| json!({"cluster":id,"method":m,"path":p,"body":b,"confirm":"yes"});
    let _ = a.call("request", req("DELETE", "/sg-live-test", "")).await;
    assert_eq!(a.call("request", req("PUT", "/sg-live-test", r#"{"settings":{"number_of_replicas":0}}"#)).await.unwrap()["status"], 200);
    let d = a.call("request", req("PUT", "/sg-live-test/_doc/1?refresh=true", r#"{"n":9007199254740993,"t":"a"}"#)).await.unwrap(); assert_eq!(d["status"], 201, "{d}");
    let (e, t) = tool(&a, "search", json!({"cluster":"c","index":"sg-live-test","body":{"query":{"match_all":{}}}})).await; assert!(!e && t.contains("9007199254740993"), "{t}");
    for (n, x) in [("cluster_health", json!({})), ("diagnose", json!({})), ("list_indices", json!({})), ("get_mapping", json!({"index":"sg-live-test"})), ("explain_allocation", json!({"index":"sg-live-test","shard":0,"primary":true})), ("validate_query", json!({"index":"sg-live-test","query":{"match_all":{}}})), ("get_document", json!({"index":"sg-live-test","id":"1"}))] { let mut x = x; x["cluster"] = json!("c"); let r = tool(&a, n, x).await; assert!(!r.0, "{n}: {}", r.1); if n == "diagnose" { println!("{}", r.1); assert!(r.1.contains("\"notChecked\":[]"), "{}", r.1) } }
    let q = if o["distribution"] == "opensearch" { "source=sg-live-test | head 1" } else { "FROM sg-live-test | LIMIT 1" }; println!("esql/ppl: {:?}", tool(&a, "run_esql", json!({"cluster":"c","query":q})).await);
    let g: Value = serde_json::from_str(&tool(&a, "get_document", json!({"cluster":"c","index":"sg-live-test","id":"1"})).await.1).unwrap();
    let up = json!({"cluster":"c","index":"sg-live-test","id":"1","doc":{"t":"b"},"seq_no":g["_seq_no"],"primary_term":g["_primary_term"]});
    for stale in [false, true] { let (a2, u2) = (a.clone(), up.clone()); let h = tokio::spawn(async move { tool(&a2, "update_document", u2).await }); let p = pending(&a).await; a.call("approvals.answer", json!({"id":p["id"],"yes":true})).await.unwrap(); let r = h.await.unwrap(); assert_eq!(r.0, stale, "{}", r.1); }
    assert_eq!(a.call("request", req("DELETE", "/sg-live-test", "")).await.unwrap()["status"], 200);
}
#[test] fn memory_secrets_say_so() { assert_eq!(MemorySecrets::default().set("a", "b"), Ok(false)); }
