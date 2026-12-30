//! Talking to Warracker: login, requests, file access.

use std::io::Write;
use std::path::PathBuf;

use reqwest::{Method, Response, StatusCode, multipart};
use serde_json::{Value, json};
use tokio::sync::Mutex;

pub type Res<T> = std::result::Result<T, String>;

#[derive(Clone, Default)]
pub struct Config {
    pub url: String,
    pub username: String,
    pub password: Option<String>,
    pub password_file: Option<PathBuf>,
    pub files_dir: Option<PathBuf>,
}

impl Config {
    pub fn from_env() -> Self {
        let get = |name: &str| std::env::var(name).ok().filter(|v| !v.trim().is_empty());
        Config {
            url: get("WARRACKER_URL").unwrap_or_default(),
            username: get("WARRACKER_USERNAME").unwrap_or_default(),
            password: get("WARRACKER_PASSWORD"),
            password_file: get("WARRACKER_PASSWORD_FILE").map(expand_home),
            files_dir: get("WARRACKER_FILES_DIR").map(expand_home),
        }
    }
}

fn expand_home(path: String) -> PathBuf {
    match (path.strip_prefix("~/"), std::env::var_os("HOME")) {
        (Some(rest), Some(home)) => PathBuf::from(home).join(rest),
        _ => PathBuf::from(path),
    }
}

pub struct Upload {
    pub field: &'static str,
    pub name: String,
    pub bytes: Vec<u8>,
}

#[derive(Default)]
pub enum Body {
    #[default]
    Empty,
    Json(Value),
    Form(Vec<(String, String)>, Vec<Upload>),
}

pub struct Client {
    config: Config,
    http: reqwest::Client,
    token: Mutex<Option<String>>,
}

impl Client {
    pub fn new(config: Config) -> Self {
        let http = reqwest::Client::builder()
            .timeout(std::time::Duration::from_secs(120))
            .build()
            .expect("HTTP client");
        Client { config, http, token: Mutex::new(None) }
    }

    fn url(&self, path: &str) -> Res<String> {
        if self.config.url.is_empty() {
            return Err("Missing environment variable WARRACKER_URL".into());
        }
        Ok(format!("{}/api/{path}", self.config.url.trim_end_matches('/')))
    }

    async fn login(&self) -> Res<String> {
        let password = match (&self.config.password_file, &self.config.password) {
            (Some(file), _) => std::fs::read_to_string(file)
                .map_err(|e| format!("Cannot read WARRACKER_PASSWORD_FILE: {e}"))?
                .trim_end_matches(['\r', '\n'])
                .to_string(),
            (None, Some(password)) => password.clone(),
            (None, None) => return Err("Set WARRACKER_PASSWORD_FILE or WARRACKER_PASSWORD".into()),
        };
        let response = self
            .http
            .post(self.url("auth/login")?)
            .json(&json!({"username": self.config.username, "password": password}))
            .send()
            .await
            .map_err(|e| format!("Cannot reach Warracker: {e}"))?;
        if !response.status().is_success() {
            return Err(format!("Login failed: {}", error_text(response).await));
        }
        let body: Value = response.json().await.map_err(|e| e.to_string())?;
        body["token"].as_str().map(str::to_string).ok_or_else(|| "Login gave no token".into())
    }

    /// Authenticated request; logs in again once if the token has expired.
    pub async fn send(&self, method: Method, path: &str, body: &Body) -> Res<Response> {
        let mut token = self.token.lock().await;
        let mut retried = false;
        loop {
            if token.is_none() {
                *token = Some(self.login().await?);
            }
            let mut request = self
                .http
                .request(method.clone(), self.url(path)?)
                .bearer_auth(token.as_deref().unwrap_or_default());
            request = match body {
                Body::Empty => request,
                Body::Json(value) => request.json(value),
                Body::Form(fields, files) => {
                    let mut form = multipart::Form::new();
                    for (name, value) in fields {
                        form = form.text(name.clone(), value.clone());
                    }
                    for file in files {
                        let part = multipart::Part::bytes(file.bytes.clone()).file_name(file.name.clone());
                        form = form.part(file.field, part);
                    }
                    request.multipart(form)
                }
            };
            let response = request.send().await.map_err(|e| format!("Cannot reach Warracker: {e}"))?;
            if response.status() == StatusCode::UNAUTHORIZED && !retried {
                retried = true;
                *token = None;
                continue;
            }
            if response.status().is_client_error() || response.status().is_server_error() {
                return Err(error_text(response).await);
            }
            return Ok(response);
        }
    }

    pub async fn call(&self, method: Method, path: &str, body: Body) -> Res<Value> {
        let text = self.send(method, path, &body).await?.text().await.map_err(|e| e.to_string())?;
        if text.is_empty() {
            return Ok(json!({}));
        }
        serde_json::from_str(&text).map_err(|e| format!("Unexpected answer: {e}"))
    }

    pub async fn get(&self, path: &str) -> Res<Value> {
        self.call(Method::GET, path, Body::Empty).await
    }

    fn files_dir(&self) -> Res<PathBuf> {
        let dir = self.config.files_dir.as_ref().ok_or("Missing environment variable WARRACKER_FILES_DIR")?;
        dir.canonicalize().map_err(|e| format!("WARRACKER_FILES_DIR: {e}"))
    }

    /// Read a file to upload, only from WARRACKER_FILES_DIR.
    pub fn open_upload(&self, field: &'static str, path: &str) -> Res<Upload> {
        let root = self.files_dir()?;
        let refuse = || format!("File must exist inside {}: {path}", root.display());
        let file = root.join(path).canonicalize().map_err(|_| refuse())?;
        if !file.starts_with(&root) || !file.is_file() {
            return Err(refuse());
        }
        let name = file.file_name().ok_or_else(refuse)?.to_string_lossy().into_owned();
        Ok(Upload { field, name, bytes: std::fs::read(&file).map_err(|e| e.to_string())? })
    }

    /// Write a download into WARRACKER_FILES_DIR without overwriting anything.
    pub fn save(&self, name: &str, bytes: &[u8]) -> Res<String> {
        let target = self.files_dir()?.join(name);
        let mut file = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&target)
            .map_err(|e| format!("Cannot create {}: {e}", target.display()))?;
        file.write_all(bytes).map_err(|e| e.to_string())?;
        Ok(target.display().to_string())
    }
}

async fn error_text(response: Response) -> String {
    let status = response.status().as_u16();
    let text = response.text().await.unwrap_or_default();
    let message = serde_json::from_str::<Value>(&text)
        .ok()
        .and_then(|b| b["error"].as_str().or(b["message"].as_str()).map(str::to_string))
        .unwrap_or_else(|| text.chars().take(200).collect());
    format!("HTTP {status}: {message}")
}
