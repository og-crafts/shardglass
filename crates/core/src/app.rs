use crate::{ai, gate::{self, Class}, mcp, store::*, transport::{self, Answer}};
use serde_json::{json, Value};
use std::{collections::{HashMap, VecDeque}, path::PathBuf, sync::{Arc, Mutex, RwLock}, time::{Duration, SystemTime, UNIX_EPOCH}};
use tokio::sync::{broadcast, oneshot};

pub struct App {
    dir: PathBuf,
    clusters: RwLock<Vec<Cluster>>,
    pub(crate) settings: RwLock<Settings>,
    pub(crate) secrets: Arc<dyn Secrets>,
    http: Mutex<HashMap<String, reqwest::Client>>,
    waiting: Mutex<HashMap<String, (Value, oneshot::Sender<bool>)>>,
    activity: Mutex<VecDeque<Value>>,
    pub events: broadcast::Sender<Value>,
    pub(crate) mcp: tokio::sync::Mutex<Option<mcp::Running>>,
    pub(crate) chats: Mutex<HashMap<String, ai::Chat>>,
    /// How long a change waits for the person.
    pub patience: Duration,
    problems: Vec<String>,
    /// Held while a cluster’s address and secret change together.
    pair: RwLock<()>,
    frozen: bool,
}
fn now() -> u64 { SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64) }

impl App {
    pub fn new(dir: PathBuf, secrets: Arc<dyn Secrets>) -> Arc<Self> {
        let (mut problems, mut frozen) = (vec![], false);
        let mut keep = |file: &str, e: String| {
            // never save over a file that couldn't be read
            frozen |= std::fs::copy(dir.join(file), dir.join(format!("{file}.unreadable-{}", now()))).is_err(); problems.push(e)
        };
        let clusters = load(&dir, "clusters.json").unwrap_or_else(|e| { keep("clusters.json", e); vec![] });
        let settings = load(&dir, "settings.json").unwrap_or_else(|e| { keep("settings.json", e); Settings::default() });
        Arc::new(Self { dir, clusters: RwLock::new(clusters), settings: RwLock::new(settings), secrets, http: Default::default(), waiting: Default::default(), activity: Default::default(),
            events: broadcast::channel(256).0, mcp: Default::default(), chats: Default::default(), patience: Duration::from_secs(300), problems, pair: Default::default(), frozen })
    }
    pub fn clusters(&self) -> Vec<Cluster> { self.clusters.read().unwrap().clone() }
    pub fn cluster(&self, id: &str) -> Result<Cluster, String> { self.clusters().into_iter().find(|c| c.id == id).ok_or("That cluster isn’t in the list any more.".into()) }
    pub(crate) fn emit(&self, v: Value) { let _ = self.events.send(v); }
    pub(crate) fn log(&self, mut v: Value) {
        v["at"] = json!(now());
        let mut a = self.activity.lock().unwrap(); a.push_front(v); a.truncate(500); drop(a);
        self.emit(json!({ "event": "activity" }));
    }
    fn secret(&self, c: &Cluster) -> Result<Secret, String> {
        match self.secrets.get(&format!("cluster:{}", c.id)) {
            Ok(s) => Ok(s.and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default()),
            Err(_) if c.auth == "none" => Ok(Secret::default()),
            Err(e) => Err(e),
        }
    }

    pub(crate) async fn raw(&self, c: &Cluster, m: &str, p: &str, body: Option<&str>) -> Result<Answer, String> {
        let (s, http) = {
            let _p = self.pair.read().unwrap();
            let n = self.cluster(&c.id)?;
            // never a new password to an old address
            if (&n.url, &n.auth, &n.username, n.insecure, &n.proxy, &n.ca_pem) != (&c.url, &c.auth, &c.username, c.insecure, &c.proxy, &c.ca_pem) { return Err("The cluster’s settings changed meanwhile. Try again.".into()); }
            let s = self.secret(c)?;
            let mut h = self.http.lock().unwrap(); let http = match h.get(&c.id) { Some(x) => x.clone(), None => { let x = transport::client(c, &s)?; h.insert(c.id.clone(), x.clone()); x } }; drop(h); (s, http) };
        transport::send(&http, c, &s, m, p, body).await
    }

    /// A request the person made in the app.
    async fn request(&self, a: &Value) -> Result<Value, String> {
        let c = self.cluster(&arg::<String>(a, "cluster")?)?;
        let (m, p): (String, String) = (arg(a, "method")?, arg(a, "path")?);
        let body: String = arg::<Option<String>>(a, "body")?.unwrap_or_default();
        let class = gate::classify(&m, &p, &body)?;
        if class != Class::Read {
            if c.read_only { return Err(format!("“{}” is set to read-only in Shardglass.", c.name)); }
            // people may use endpoints we don't know, with the same care as destructive ones
            let typed = c.env == Env::Prod && class != Class::Write || c.env == Env::Qa && matches!(class, Class::Destructive | Class::Unknown);
            let careful = typed || matches!(class, Class::Destructive | Class::Unknown) || c.env == Env::Prod;
            let given: Option<String> = arg(a, "confirm")?;
            if careful && given.as_deref() != Some(if typed { c.name.as_str() } else { "yes" }) {
                return Ok(json!({ "needsConfirm": { "class": class, "typed": typed, "name": c.name, "env": c.env, "method": m, "path": p } }));
            }
            self.log(json!({ "who": "You", "tool": format!("{m} {p}"), "cluster": c.name, "ok": true }));
        }
        Ok(json!(self.raw(&c, &m, &p, Some(&body)).await?))
    }

    /// Waits for the person to allow exactly this change on exactly this cluster as it is now.
    pub(crate) async fn approve(&self, who: &str, c: &Cluster, m: &str, p: &str, body: &str) -> Result<(), String> {
        let id = random_hex(12);
        let (tx, rx) = oneshot::channel();
        let ask = json!({ "id": id, "who": who, "clusterId": c.id, "cluster": c.name, "env": c.env, "method": m, "path": p, "body": body, "at": now() });
        {
            let mut w = self.waiting.lock().unwrap();
            if w.len() >= 20 { return Err("Too many changes are waiting for an answer.".into()); }
            w.insert(id.clone(), (ask, tx));
        }
        // also when the asking side goes away
        struct Gone<'a>(&'a App, String);
        impl Drop for Gone<'_> { fn drop(&mut self) { self.0.waiting.lock().unwrap().remove(&self.1); self.0.emit(json!({ "event": "approvals" })); } }
        let _gone = Gone(self, id);
        self.emit(json!({ "event": "approvals" }));
        match tokio::time::timeout(self.patience, rx).await {
            Ok(Ok(true)) => {}
            Ok(_) => return Err("The person said no to this change.".into()),
            Err(_) => return Err("Nobody answered in time. Nothing was changed.".into()),
        }
        let same = self.cluster(&c.id).is_ok_and(|n| json!(n) == json!(c));
        if same { Ok(()) } else { Err("The cluster’s settings changed while this waited. Nothing was changed.".into()) }
    }

    fn save_clusters(&self, f: impl FnOnce(&mut Vec<Cluster>) -> Result<(), String>) -> Result<(), String> {
        if self.frozen { return Err("The saved clusters couldn’t be read or backed up, so nothing is saved over them.".into()); }
        let mut w = self.clusters.write().unwrap(); let mut next = w.clone(); f(&mut next)?;
        save(&self.dir, "clusters.json", &next)?; *w = next; Ok(())
    }
    pub(crate) fn save_settings(&self, f: impl FnOnce(&mut Settings)) -> Result<(), String> {
        if self.frozen { return Err("The saved settings couldn’t be read or backed up, so nothing is saved over them.".into()); }
        let mut w = self.settings.write().unwrap(); let mut next = w.clone(); f(&mut next);
        save(&self.dir, "settings.json", &next)?; *w = next; Ok(())
    }

    fn save_cluster(&self, a: &Value) -> Result<Value, String> {
        let mut c: Cluster = arg(a, "cluster")?;
        let given: Option<Secret> = arg(a, "secret")?;
        c.name = c.name.trim().to_string();
        if c.name.is_empty() { return Err("Give the cluster a name.".into()); }
        let url = transport::check_url(&c.url)?; c.url = url.as_str().trim_end_matches('/').to_string();
        if !["none", "basic", "apikey", "bearer"].contains(&c.auth.as_str()) { return Err("Unknown sign-in kind.".into()); }
        if c.env == Env::Prod && c.ai.access == Access::Write { return Err("AI can’t change a production cluster.".into()); }
        if c.id.is_empty() { c.id = random_hex(8); }
        if self.clusters().iter().any(|o| o.id != c.id && o.name == c.name) { return Err("Another cluster has that name.".into()); }
        let old = self.cluster(&c.id).ok();
        // a saved password never follows the cluster to another server
        let moved = old.as_ref().is_some_and(|o| transport::check_url(&o.url).map(|u| u.origin()) != Ok(url.origin()));
        // connection checks turned off, or a proxy added, could expose it too
        let weaker = old.as_ref().is_some_and(|o| (c.insecure && !o.insecure) || c.proxy != o.proxy || c.ca_pem != o.ca_pem);
        let key = format!("cluster:{}", c.id);
        let has = match self.secrets.get(&key) { Ok(s) => s.is_some(), Err(_) => c.auth != "none" || old.as_ref().is_some_and(|o| o.auth != "none") };
        if (moved || weaker) && given.is_none() && has { return Err("Enter the password or key again: the server, proxy or certificate settings changed.".into()); }
        transport::client(&c, given.as_ref().unwrap_or(&Secret::default()))?;
        let _p = self.pair.write().unwrap();
        let before = if given.is_some() { self.secrets.get(&key).ok().flatten() } else { None };
        let replaced = given.is_some();
        let mut stored = None;
        if let Some(s) = given { stored = Some(self.secrets.set(&key, &serde_json::to_string(&s).unwrap())?); }
        let saved = self.save_clusters(|l| { match l.iter_mut().find(|o| o.id == c.id) { Some(o) => *o = c.clone(), None => l.push(c.clone()) } Ok(()) });
        self.http.lock().unwrap().remove(&c.id);
        if let Err(e) = saved {
            if replaced { match before { Some(b) => { let _ = self.secrets.set(&key, &b); } None => self.secrets.remove(&key) } }
            return Err(e);
        }
        Ok(json!({ "cluster": c, "secretKept": stored }))
    }

    async fn overview(&self, id: &str) -> Result<Value, String> {
        let c = self.cluster(id)?;
        let get = |p: &'static str| { let c = c.clone(); async move {
            let r = self.raw(&c, "GET", p, None).await?;
            if r.status >= 400 { return Err(format!("The cluster answered {}.{}", r.status, if r.status == 401 { " Check the user name and password." } else { "" })); }
            serde_json::from_str::<Value>(&r.body).map_err(|_| "The answer wasn’t JSON. Is this an Elasticsearch or OpenSearch address?".to_string())
        } };
        let root = get("/").await?;
        if root["version"]["number"].as_str().is_none() { return Err("This address answers, but not as Elasticsearch or OpenSearch.".into()); }
        let (h, s) = tokio::join!(get("/_cluster/health"), get("/_cluster/stats"));
        Ok(json!({ "version": root["version"]["number"], "distribution": root["version"].get("distribution").cloned().unwrap_or(json!("elasticsearch")), "clusterName": root["cluster_name"],
            "health": h.as_ref().ok(), "healthError": h.as_ref().err(), "docs": s.as_ref().ok().map(|s| s["indices"]["docs"]["count"].clone()), "bytes": s.as_ref().ok().map(|s| s["indices"]["store"]["size_in_bytes"].clone()), "indices": s.as_ref().ok().map(|s| s["indices"]["count"].clone()) }))
    }

    pub async fn call(self: &Arc<Self>, cmd: &str, a: Value) -> Result<Value, String> {
        match cmd {
            "start" => Ok(json!({ "clusters": self.clusters(), "settings": &*self.settings.read().unwrap(), "problems": self.problems, "version": env!("CARGO_PKG_VERSION") })),
            "clusters.list" => Ok(json!(self.clusters())),
            "clusters.save" => self.save_cluster(&a),
            "clusters.delete" => {
                let id: String = arg(&a, "id")?;
                self.save_clusters(|l| { l.retain(|c| c.id != id); Ok(()) })?;
                self.secrets.remove(&format!("cluster:{id}")); self.http.lock().unwrap().remove(&id); Ok(Value::Null)
            }
            "clusters.test" => {
                let (c, s): (Cluster, Option<Secret>) = (arg(&a, "cluster")?, arg(&a, "secret")?);
                // without a typed secret, only an unchanged saved cluster may be tested with its stored one
                let s = match s { Some(s) => s, None => match self.cluster(&c.id) { Ok(o) if o.url == c.url && o.insecure == c.insecure && o.proxy == c.proxy && o.ca_pem == c.ca_pem => self.secret(&c)?, _ => Secret::default() } };
                let r = transport::send(&transport::client(&c, &s)?, &c, &s, "GET", "/", None).await?;
                if r.status == 401 || r.status == 403 { return Err(format!("The cluster answered {}: the sign-in wasn’t accepted.", r.status)); }
                let v: Value = serde_json::from_str(&r.body).map_err(|_| format!("The address answered {} but not as Elasticsearch or OpenSearch.", r.status))?;
                if v["version"]["number"].is_null() { return Err("The address answers, but not as Elasticsearch or OpenSearch.".into()); }
                Ok(json!({ "version": v["version"]["number"], "distribution": v["version"].get("distribution").cloned().unwrap_or(json!("elasticsearch")), "clusterName": v["cluster_name"], "ms": r.ms }))
            }
            "request" => self.request(&a).await,
            "overview" => self.overview(&arg::<String>(&a, "cluster")?).await,
            "diagnose" => { let c = self.cluster(&arg::<String>(&a, "cluster")?)?; self.diagnose(&c, None).await }
            "approvals.list" => { let mut v: Vec<Value> = self.waiting.lock().unwrap().values().map(|x| x.0.clone()).collect(); v.sort_by_key(|x| x["at"].as_u64()); Ok(json!(v)) }
            "approvals.answer" => {
                let (id, yes): (String, bool) = (arg(&a, "id")?, arg(&a, "yes")?);
                let (_, tx) = self.waiting.lock().unwrap().remove(&id).ok_or("That question has expired.")?;
                tx.send(yes).map_err(|_| "That question has expired.".to_string())?; Ok(Value::Null)
            }
            "activity.list" => Ok(json!(&*self.activity.lock().unwrap())),
            "workspace.get" => Ok(load::<Value>(&self.dir, "workspace.json")?),
            "workspace.save" => { save(&self.dir, "workspace.json", &a["data"])?; Ok(Value::Null) }
            "settings.theme" => { let t: String = arg(&a, "theme")?; self.save_settings(|s| s.theme = t)?; Ok(Value::Null) }
            "mcp.set" => mcp::set(self, &a).await,
            "mcp.info" => mcp::info(self).await,
            "ai.save" | "ai.delete" | "ai.test" | "ai.send" | "ai.stop" | "ai.new" => ai::call(self, cmd, &a).await,
            _ => Err(format!("Unknown command {cmd}.")),
        }
    }
}
