//! Clusters and settings on disk (no secrets), secrets in the OS keychain.
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{collections::HashMap, path::Path, sync::Mutex};

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum Env { Local, Dev, Qa, Prod }
#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, PartialOrd)]
#[serde(rename_all = "lowercase")]
pub enum Access { Off, Read, Write }

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct AiRules { pub access: Access, pub allow: Vec<String>, pub mask: Vec<String>, pub share_values: bool }
impl Default for AiRules { fn default() -> Self { Self { access: Access::Off, allow: vec![], mask: vec![], share_values: false } } }

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Cluster {
    pub id: String, pub name: String, pub url: String, pub env: Env,
    /// none | basic | apikey | bearer
    pub auth: String,
    #[serde(default)] pub username: String,
    #[serde(default)] pub insecure: bool,
    #[serde(default)] pub ca_pem: String,
    #[serde(default)] pub proxy: String,
    #[serde(default = "timeout")] pub timeout_s: u64,
    #[serde(default)] pub read_only: bool,
    #[serde(default)] pub ai: AiRules,
}
fn timeout() -> u64 { 30 }

#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Secret { pub password: String, pub api_key: String, pub token: String, pub client_cert: String, pub client_key: String }

/// An AI connection; its key is in the keychain as `ai:<id>`.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Connection { pub id: String, pub name: String, /** anthropic | openai */ pub kind: String, pub base_url: String, pub model: String }

#[derive(Clone, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Settings { pub mcp_on: bool, pub mcp_port: u16, pub connections: Vec<Connection>, pub theme: String }
impl Default for Settings { fn default() -> Self { Self { mcp_on: false, mcp_port: 4380, connections: vec![], theme: "system".into() } } }

pub trait Secrets: Send + Sync {
    /// Err: the keychain couldn’t be asked, which is not the same as having nothing.
    fn get(&self, k: &str) -> Result<Option<String>, String>;
    /// Ok(false): kept for this session only.
    fn set(&self, k: &str, v: &str) -> Result<bool, String>;
    fn remove(&self, k: &str);
}
#[derive(Default)]
pub struct MemorySecrets(Mutex<HashMap<String, String>>);
impl Secrets for MemorySecrets {
    fn get(&self, k: &str) -> Result<Option<String>, String> { Ok(self.0.lock().unwrap().get(k).cloned()) }
    fn set(&self, k: &str, v: &str) -> Result<bool, String> { self.0.lock().unwrap().insert(k.into(), v.into()); Ok(false) }
    fn remove(&self, k: &str) { self.0.lock().unwrap().remove(k); }
}
/// The OS keychain, with memory behind it when there is none. Windows limits one entry to 2560 bytes, so long
/// values (certificates) are split.
#[derive(Default)]
pub struct Keychain { session: MemorySecrets }
const PART: usize = 1000;
impl Keychain {
    fn entry(k: &str) -> Result<keyring::Entry, keyring::Error> { keyring::Entry::new("cloud.ogcrafts.shardglass", k) }
    fn write(k: &str, v: &str) -> Result<(), keyring::Error> {
        let chars: Vec<char> = v.chars().collect();
        let parts: Vec<String> = chars.chunks(PART).map(|c| c.iter().collect()).collect();
        for (i, p) in parts.iter().enumerate() { Self::entry(&format!("{k}#{i}"))?.set_password(p)?; }
        // written last: an interrupted save never reads as a whole value
        Self::entry(k)?.set_password(&parts.len().to_string())
    }
    fn read(k: &str) -> Result<Option<String>, String> {
        let get = |k: &str| match Self::entry(k).and_then(|e| e.get_password()) { Ok(s) => Ok(Some(s)), Err(keyring::Error::NoEntry) => Ok(None), Err(_) => Err("The system keychain couldn’t be read.".to_string()) };
        let Some(n) = get(k)?.and_then(|s| s.parse::<usize>().ok()) else { return Ok(None) };
        let mut out = String::new();
        for i in 0..n { match get(&format!("{k}#{i}"))? { Some(s) => out.push_str(&s), None => return Ok(None) } }
        Ok(Some(out))
    }
}
impl Secrets for Keychain {
    fn get(&self, k: &str) -> Result<Option<String>, String> { match self.session.get(k)? { Some(s) => Ok(Some(s)), None => Self::read(k) } }
    fn set(&self, k: &str, v: &str) -> Result<bool, String> {
        self.remove(k);
        match Self::write(k, v) { Ok(()) => Ok(true), Err(_) => { self.remove(k); self.session.set(k, v) } }
    }
    fn remove(&self, k: &str) {
        self.session.remove(k);
        let n: usize = Self::entry(k).ok().and_then(|e| e.get_password().ok()).and_then(|s| s.parse().ok()).unwrap_or(0);
        for i in 0..n { if let Ok(e) = Self::entry(&format!("{k}#{i}")) { let _ = e.delete_credential(); } }
        if let Ok(e) = Self::entry(k) { let _ = e.delete_credential(); }
    }
}

pub fn load<T: serde::de::DeserializeOwned + Default>(dir: &Path, file: &str) -> Result<T, String> {
    match std::fs::read_to_string(dir.join(file)) {
        Ok(s) => serde_json::from_str(&s).map_err(|e| format!("{file} couldn’t be read ({e}). It was left as it is.")),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(T::default()),
        Err(e) => Err(format!("{file} couldn’t be opened: {e}")),
    }
}
/// Written beside and renamed over, so a crash never leaves half a file.
pub fn save(dir: &Path, file: &str, v: &impl Serialize) -> Result<(), String> {
    let err = |e: std::io::Error| format!("{file} couldn’t be saved: {e}");
    std::fs::create_dir_all(dir).map_err(err)?;
    let tmp = dir.join(format!("{file}.new"));
    std::fs::write(&tmp, serde_json::to_vec_pretty(v).map_err(|e| e.to_string())?).map_err(err)?;
    std::fs::rename(&tmp, dir.join(file)).map_err(err)
}
pub fn random_hex(n: usize) -> String { let mut b = vec![0u8; n]; getrandom::fill(&mut b).expect("system randomness"); b.iter().map(|x| format!("{x:02x}")).collect() }
pub fn arg<T: serde::de::DeserializeOwned>(v: &Value, k: &str) -> Result<T, String> { serde_json::from_value(v.get(k).cloned().unwrap_or(Value::Null)).map_err(|e| format!("{k}: {e}")) }
