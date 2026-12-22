//! GitHub for RustBot Creator (D-021, D-179–D-182): the device flow sign-in, the user's
//! repositories, and sending a bot project as one commit through the Git Data API. A send
//! never overwrites commits the app did not send.

use std::collections::BTreeMap;
use std::time::Duration;

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

/// The OAuth App's client id (D-021). It is public, and the app holds no secret.
pub const CLIENT_ID: &str = "Ov23liQbIFt9vqboIA0x";
/// Public and private repositories, and the workflow files that deploy them (D-180,
/// D-187).
pub const SCOPE: &str = "repo workflow";

/// Why GitHub could not be used.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// No answer, or one that is not GitHub's.
    #[error("GitHub could not be reached: {0}")]
    Network(String),
    /// The token was revoked or has expired, so the user connects again.
    #[error("GitHub no longer accepts this sign-in")]
    SignedOut,
    /// The repository has commits that this app did not send (D-181).
    #[error("the repository has commits that were not sent from here")]
    Changed,
    /// The repository or its branch was renamed or deleted, or the user can no longer
    /// reach it.
    #[error("the repository or its branch is not there any more")]
    Missing,
    /// GitHub refused, e.g. a repository name that is taken.
    #[error("GitHub answered {status}: {message}")]
    Api {
        /// The HTTP status.
        status: u16,
        /// GitHub's message.
        message: String,
    },
}

impl Error {
    /// Whether the same call may work a moment later: GitHub was not reached, or was
    /// down.
    #[must_use]
    pub fn may_pass(&self) -> bool {
        matches!(
            self,
            Self::Network(_)
                | Self::Api {
                    status: 500..=599,
                    ..
                }
        )
    }
}

/// A sign-in in progress: the user types `user_code` at `verification_uri`.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct DeviceCode {
    /// What the app polls with.
    pub device_code: String,
    /// What the user types.
    pub user_code: String,
    /// Where the user types it.
    pub verification_uri: String,
    /// Seconds until the code expires.
    pub expires_in: u64,
    /// Seconds to wait between polls.
    pub interval: u64,
}

/// How a sign-in stands.
#[derive(Debug, PartialEq, Eq)]
pub enum SignIn {
    /// Not yet: poll again after the interval.
    Waiting,
    /// Polled too often: wait this many seconds between polls from now on.
    SlowDown(u64),
    /// Signed in, with this token.
    Token(String),
    /// The code expired before the user typed it.
    Expired,
    /// The user declined.
    Denied,
}

/// One of the user's repositories.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Repository {
    /// `owner/name`.
    pub full_name: String,
    /// The branch the project is sent to.
    pub default_branch: String,
    /// Its page on GitHub.
    pub html_url: String,
    /// Whether only invited people see it.
    pub private: bool,
}

/// What a send did.
#[derive(Debug, PartialEq, Eq)]
pub enum Sent {
    /// It made this commit.
    Commit(String),
    /// The repository has the project as it is already, at this commit.
    Unchanged(String),
}

/// GitHub's API and its web site, where the device flow lives.
#[derive(Debug)]
pub struct Github {
    api: String,
    web: String,
    agent: ureq::Agent,
}

impl Default for Github {
    fn default() -> Self {
        Self::new("https://api.github.com", "https://github.com")
    }
}

impl Github {
    /// GitHub at other addresses, e.g. a stand-in in tests.
    #[must_use]
    pub fn new(api: &str, web: &str) -> Self {
        let agent = ureq::Agent::config_builder()
            .http_status_as_error(false)
            // GitHub redirects a renamed repository's calls: the token is not sent on.
            .max_redirects(0)
            .timeout_global(Some(Duration::from_secs(60)))
            .user_agent(concat!("rustbot-creator/", env!("CARGO_PKG_VERSION")))
            .build()
            .into();
        Self {
            api: api.trim_end_matches('/').to_owned(),
            web: web.trim_end_matches('/').to_owned(),
            agent,
        }
    }

    /// Starts the device flow (D-021) for [`SCOPE`].
    ///
    /// # Errors
    /// The network, or GitHub refusing.
    pub fn start_sign_in(&self) -> Result<DeviceCode, Error> {
        let value = self.form(
            "/login/device/code",
            &[("client_id", CLIENT_ID), ("scope", SCOPE)],
        )?;
        serde_json::from_value(value).map_err(|e| Error::Network(e.to_string()))
    }

    /// Asks whether the user has typed the code yet.
    ///
    /// # Errors
    /// The network, or an answer the device flow does not have.
    pub fn poll_sign_in(&self, code: &DeviceCode) -> Result<SignIn, Error> {
        let value = self.form(
            "/login/oauth/access_token",
            &[
                ("client_id", CLIENT_ID),
                ("device_code", &code.device_code),
                ("grant_type", "urn:ietf:params:oauth:grant-type:device_code"),
            ],
        )?;
        if let Some(token) = value["access_token"].as_str() {
            return Ok(SignIn::Token(token.to_owned()));
        }
        match value["error"].as_str() {
            Some("authorization_pending") => Ok(SignIn::Waiting),
            Some("slow_down") => Ok(SignIn::SlowDown(
                value["interval"].as_u64().unwrap_or(code.interval + 5),
            )),
            Some("expired_token") => Ok(SignIn::Expired),
            Some("access_denied") => Ok(SignIn::Denied),
            _ => Err(Error::Api {
                status: 200,
                message: value["error_description"]
                    .as_str()
                    .or(value["error"].as_str())
                    .unwrap_or("an unknown answer")
                    .to_owned(),
            }),
        }
    }

    /// The login of the user the token belongs to.
    ///
    /// # Errors
    /// As every call: the network, [`Error::SignedOut`] or GitHub's error.
    pub fn user(&self, token: &str) -> Result<String, Error> {
        let value = self.api("GET", "/user", token, None)?;
        value["login"]
            .as_str()
            .map(str::to_owned)
            .ok_or_else(|| unexpected(&value))
    }

    /// The user's repositories that the token can write to, recently changed first.
    ///
    /// # Errors
    /// As [`Github::user`].
    pub fn repositories(&self, token: &str) -> Result<Vec<Repository>, Error> {
        #[derive(Deserialize)]
        struct Listed {
            #[serde(flatten)]
            repository: Repository,
            #[serde(default)]
            permissions: BTreeMap<String, bool>,
        }
        let mut repositories = Vec::new();
        // shortcut: the 300 most recently changed; add a search if users have more.
        for page in 1..=3 {
            let path = format!(
                "/user/repos?per_page=100&sort=updated&affiliation=owner,collaborator,organization_member&page={page}"
            );
            let value = self.api("GET", &path, token, None)?;
            let listed: Vec<Listed> =
                serde_json::from_value(value).map_err(|e| Error::Network(e.to_string()))?;
            let full = listed.len() == 100;
            repositories.extend(
                listed
                    .into_iter()
                    .filter(|l| l.permissions.get("push").copied().unwrap_or(true))
                    .map(|l| l.repository),
            );
            if !full {
                break;
            }
        }
        Ok(repositories)
    }

    /// Creates a repository of the user's with a first commit, so it can be sent to.
    ///
    /// # Errors
    /// As [`Github::user`], e.g. when the name is taken.
    pub fn create_repository(
        &self,
        token: &str,
        name: &str,
        private: bool,
    ) -> Result<Repository, Error> {
        let body = json!({
            "name": name,
            "private": private,
            "auto_init": true,
            "description": "A Discord bot made with RustBot Creator",
        });
        let value = self.api("POST", "/user/repos", token, Some(&body))?;
        serde_json::from_value(value).map_err(|e| Error::Network(e.to_string()))
    }

    /// The commit at the top of the repository's default branch, or `None` while the
    /// repository is empty.
    ///
    /// # Errors
    /// As [`Github::user`].
    pub fn head(&self, token: &str, repository: &Repository) -> Result<Option<String>, Error> {
        let path = format!(
            "/repos/{}/git/ref/heads/{}",
            path_parts(&repository.full_name),
            path_parts(&repository.default_branch)
        );
        match self.call("GET", &self.url(&path), Some(token), None)? {
            (200, value) => value["object"]["sha"]
                .as_str()
                .map(|sha| Some(sha.to_owned()))
                .ok_or_else(|| unexpected(&value)),
            // An empty repository has no branch yet.
            (404 | 409, _) => Ok(None),
            (status, value) => Err(failure(status, &value)),
        }
    }

    /// Sends `files` (paths with `/`) as the whole project, in one commit on the default
    /// branch. `expected` is the commit sent last, or `None` for an empty repository.
    /// Anything else at the top of the branch is not overwritten, except, with `None`,
    /// the `.gitignore` commit an earlier send that failed partway made.
    ///
    /// # Errors
    /// [`Error::Changed`] when the branch is not at `expected`, also when it moves during
    /// the send, [`Error::Missing`] when it is gone, and the errors of every call.
    pub fn send(
        &self,
        token: &str,
        repository: &Repository,
        expected: Option<&str>,
        files: &BTreeMap<String, Vec<u8>>,
        message: &str,
    ) -> Result<Sent, Error> {
        let head = self.head(token, repository)?;
        let repo = format!("/repos/{}", path_parts(&repository.full_name));
        let ours = match (&head, expected) {
            (Some(head), None) => self.is_first_commit(token, &repo, head)?,
            (None, Some(_)) => return Err(Error::Missing),
            _ => false,
        };
        if head.as_deref() != expected && !ours {
            return Err(Error::Changed);
        }
        let head = match head {
            Some(head) => head,
            None => self.first_commit(token, &repo, files, message)?,
        };
        let commit = self.api("GET", &format!("{repo}/git/commits/{head}"), token, None)?;
        let base_tree = sha(&commit["tree"])?;

        let mut entries = Vec::new();
        for (path, bytes) in files {
            let entry = if let Ok(text) = std::str::from_utf8(bytes) {
                json!({ "path": path, "mode": "100644", "type": "blob", "content": text })
            } else {
                let body = json!({ "content": base64(bytes), "encoding": "base64" });
                let blob = self.api("POST", &format!("{repo}/git/blobs"), token, Some(&body))?;
                json!({ "path": path, "mode": "100644", "type": "blob", "sha": sha(&blob)? })
            };
            entries.push(entry);
        }
        // No base tree: the tree is the whole project, so a file deleted here goes there.
        let body = json!({ "tree": entries });
        let tree = sha(&self.api("POST", &format!("{repo}/git/trees"), token, Some(&body))?)?;
        if tree == base_tree {
            return Ok(Sent::Unchanged(head));
        }
        let body = json!({ "message": message, "tree": tree, "parents": [head] });
        let commit = sha(&self.api("POST", &format!("{repo}/git/commits"), token, Some(&body))?)?;
        let path = format!(
            "{repo}/git/refs/heads/{}",
            path_parts(&repository.default_branch)
        );
        let body = json!({ "sha": commit, "force": false });
        match self.call("PATCH", &self.url(&path), Some(token), Some(&body))? {
            (200, _) => Ok(Sent::Commit(commit)),
            // Not a fast-forward: someone sent a commit meanwhile.
            (409 | 422, _) => Err(Error::Changed),
            (status, value) => Err(failure(status, &value)),
        }
    }

    /// Sets the Actions secret `name` of the repository to `value` (D-184), sealed for the
    /// repository's public key so only GitHub's runners can read it.
    ///
    /// # Errors
    /// As every call, or a key GitHub sent that is not one.
    pub fn set_secret(
        &self,
        token: &str,
        repository: &Repository,
        name: &str,
        value: &str,
    ) -> Result<(), Error> {
        let repo = format!("/repos/{}", path_parts(&repository.full_name));
        let key = self.api(
            "GET",
            &format!("{repo}/actions/secrets/public-key"),
            token,
            None,
        )?;
        let (Some(key_id), Some(public)) = (key["key_id"].as_str(), key["key"].as_str()) else {
            return Err(unexpected(&key));
        };
        let encrypted = seal(public, value.as_bytes()).ok_or_else(|| unexpected(&key))?;
        let body = json!({ "encrypted_value": encrypted, "key_id": key_id });
        let path = format!("{repo}/actions/secrets/{}", path_parts(name));
        self.api("PUT", &path, token, Some(&body)).map(drop)
    }

    /// The Git Data API does not work on an empty repository, so its first file goes in
    /// through the contents API. The commit made.
    fn first_commit(
        &self,
        token: &str,
        repo: &str,
        files: &BTreeMap<String, Vec<u8>>,
        message: &str,
    ) -> Result<String, Error> {
        let gitignore = files
            .get(".gitignore")
            .map_or(&b"target/\n.env\n"[..], Vec::as_slice);
        let body = json!({ "message": message, "content": base64(gitignore) });
        let value = self.api(
            "PUT",
            &format!("{repo}/contents/.gitignore"),
            token,
            Some(&body),
        )?;
        sha(&value["commit"])
    }

    /// Whether `commit` is what [`Self::first_commit`] makes: no parents, and only
    /// `.gitignore` in its tree.
    fn is_first_commit(&self, token: &str, repo: &str, commit: &str) -> Result<bool, Error> {
        let value = self.api("GET", &format!("{repo}/git/commits/{commit}"), token, None)?;
        if value["parents"]
            .as_array()
            .is_none_or(|parents| !parents.is_empty())
        {
            return Ok(false);
        }
        let tree = sha(&value["tree"])?;
        let tree = self.api("GET", &format!("{repo}/git/trees/{tree}"), token, None)?;
        let paths: Vec<&str> = tree["tree"].as_array().map_or_else(Vec::new, |entries| {
            entries.iter().filter_map(|e| e["path"].as_str()).collect()
        });
        Ok(paths == [".gitignore"])
    }

    fn url(&self, path: &str) -> String {
        format!("{}{path}", self.api)
    }

    /// An API call that must succeed: its JSON.
    fn api(
        &self,
        method: &str,
        path: &str,
        token: &str,
        body: Option<&Value>,
    ) -> Result<Value, Error> {
        match self.call(method, &self.url(path), Some(token), body)? {
            (200..300, value) => Ok(value),
            (status, value) => Err(failure(status, &value)),
        }
    }

    /// A device flow call, which answers JSON with status 200 even for its errors.
    fn form(&self, path: &str, fields: &[(&str, &str)]) -> Result<Value, Error> {
        let response = self
            .agent
            .post(format!("{}{path}", self.web))
            .header("Accept", "application/json")
            .send_form(fields.iter().copied());
        match read(response)? {
            (200..300, value) => Ok(value),
            (status, value) => Err(failure(status, &value)),
        }
    }

    fn call(
        &self,
        method: &str,
        url: &str,
        token: Option<&str>,
        body: Option<&Value>,
    ) -> Result<(u16, Value), Error> {
        let response = if method == "GET" {
            headers(self.agent.get(url), token).call()
        } else {
            let request = match method {
                "PUT" => self.agent.put(url),
                "PATCH" => self.agent.patch(url),
                _ => self.agent.post(url),
            };
            let body = body.map_or_else(String::new, Value::to_string);
            headers(request, token)
                .header("Content-Type", "application/json")
                .send(body)
        };
        read(response)
    }
}

/// The headers of every API call.
fn headers<B>(request: ureq::RequestBuilder<B>, token: Option<&str>) -> ureq::RequestBuilder<B> {
    let request = request
        .header("Accept", "application/vnd.github+json")
        .header("X-GitHub-Api-Version", "2022-11-28");
    match token {
        Some(token) => request.header("Authorization", format!("Bearer {token}")),
        None => request,
    }
}

/// The status and the JSON of an answer; `Null` when it has none.
fn read(
    response: Result<ureq::http::Response<ureq::Body>, ureq::Error>,
) -> Result<(u16, Value), Error> {
    let mut response = response.map_err(|e| Error::Network(e.to_string()))?;
    let status = response.status().as_u16();
    let bytes = response
        .body_mut()
        .with_config()
        .limit(64 << 20)
        .read_to_vec()
        .map_err(|e| Error::Network(e.to_string()))?;
    let value = if bytes.is_empty() {
        Value::Null
    } else {
        serde_json::from_slice(&bytes).unwrap_or(Value::Null)
    };
    match status {
        401 => Err(Error::SignedOut),
        300..=399 => Err(Error::Missing),
        _ => Ok((status, value)),
    }
}

fn failure(status: u16, value: &Value) -> Error {
    Error::Api {
        status,
        message: value["message"].as_str().unwrap_or("no message").to_owned(),
    }
}

fn unexpected(value: &Value) -> Error {
    Error::Network(format!("an unexpected answer: {value}"))
}

/// The `sha` of an object GitHub answered with.
fn sha(value: &Value) -> Result<String, Error> {
    value["sha"]
        .as_str()
        .map(str::to_owned)
        .ok_or_else(|| unexpected(value))
}

/// `owner/name` or a branch, each part percent-encoded for a URL path.
fn path_parts(text: &str) -> String {
    text.split('/')
        .map(|part| {
            part.bytes().fold(String::new(), |mut out, b| {
                if b.is_ascii_alphanumeric() || b"-._~".contains(&b) {
                    out.push(char::from(b));
                } else {
                    const HEX: &[u8; 16] = b"0123456789ABCDEF";
                    out.push('%');
                    out.push(char::from(HEX[usize::from(b >> 4)]));
                    out.push(char::from(HEX[usize::from(b & 15)]));
                }
                out
            })
        })
        .collect::<Vec<_>>()
        .join("/")
}

/// `value` sealed for the base64 X25519 key `public`, as base64: a libsodium sealed box.
fn seal(public: &str, value: &[u8]) -> Option<String> {
    let key: [u8; 32] = unbase64(public)?.try_into().ok()?;
    let sealed = crypto_box::PublicKey::from(key)
        .seal(&mut crypto_box::aead::OsRng, value)
        .ok()?;
    Some(base64(&sealed))
}

/// Standard base64 with padding, decoded; `None` for anything else.
fn unbase64(text: &str) -> Option<Vec<u8>> {
    let text = text.trim_end_matches('=');
    let mut bytes = Vec::with_capacity(text.len() * 3 / 4);
    let (mut bits, mut count) = (0u32, 0u32);
    for c in text.bytes() {
        let six = match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            _ => return None,
        };
        bits = (bits << 6) | u32::from(six);
        count += 6;
        if count >= 8 {
            count -= 8;
            bytes.push(u8::try_from((bits >> count) & 0xff).ok()?);
        }
    }
    Some(bytes)
}

/// Standard base64 with padding, for the API's binary contents.
fn base64(bytes: &[u8]) -> String {
    const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let byte = |i: usize| u32::from(chunk.get(i).copied().unwrap_or(0));
        let n = (byte(0) << 16) | (byte(1) << 8) | byte(2);
        for i in 0..4 {
            if i <= chunk.len() {
                let six = u8::try_from((n >> (18 - 6 * i)) & 63).unwrap_or(0);
                out.push(char::from(ALPHABET[usize::from(six)]));
            } else {
                out.push('=');
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;
    use std::io::{BufRead as _, BufReader, Read as _, Write as _};
    use std::net::TcpListener;
    use std::sync::mpsc::Receiver;

    use super::{Error, Github, Repository, Sent, SignIn};

    /// A stand-in for GitHub: each connection gets the next canned answer, and each
    /// request comes back as `METHOD /path body`.
    fn stand_in(answers: Vec<(u16, &'static str)>) -> (Github, Receiver<String>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = format!("http://{}", listener.local_addr().unwrap());
        let (sender, requests) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            for (status, body) in answers {
                let (mut stream, _) = listener.accept().unwrap();
                let mut reader = BufReader::new(stream.try_clone().unwrap());
                let (mut first, mut length, mut token) = (String::new(), 0, false);
                reader.read_line(&mut first).unwrap();
                loop {
                    let mut line = String::new();
                    reader.read_line(&mut line).unwrap();
                    let lower = line.to_ascii_lowercase();
                    if let Some(value) = lower.strip_prefix("content-length:") {
                        length = value.trim().parse().unwrap();
                    }
                    token |= lower.starts_with("authorization: bearer t1");
                    if line == "\r\n" {
                        break;
                    }
                }
                let mut sent = vec![0; length];
                reader.read_exact(&mut sent).unwrap();
                let request = first.split(' ').take(2).collect::<Vec<_>>().join(" ");
                let sent = String::from_utf8_lossy(&sent);
                // A test that does not look at its requests has dropped the receiver.
                let _ = sender.send(format!("{request} token={token} {sent}"));
                write!(
                    stream,
                    "HTTP/1.1 {status} X\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                )
                .unwrap();
            }
        });
        (Github::new(&address, &address), requests)
    }

    fn repository() -> Repository {
        Repository {
            full_name: "ann/my bot".to_owned(),
            default_branch: "main".to_owned(),
            html_url: "https://github.com/ann/my-bot".to_owned(),
            private: true,
        }
    }

    fn files() -> BTreeMap<String, Vec<u8>> {
        [
            ("project.toml".to_owned(), b"schema = 1\n".to_vec()),
            ("src/icon.bin".to_owned(), vec![0xff, 0, 1]),
        ]
        .into()
    }

    #[test]
    fn the_device_flow_waits_slows_down_and_signs_in() {
        let (github, requests) = stand_in(vec![
            (
                200,
                r#"{"device_code":"d1","user_code":"AB-CD","verification_uri":"https://github.com/login/device","expires_in":900,"interval":5}"#,
            ),
            (200, r#"{"error":"authorization_pending"}"#),
            (200, r#"{"error":"slow_down","interval":10}"#),
            (
                200,
                r#"{"access_token":"t1","token_type":"bearer","scope":"repo"}"#,
            ),
        ]);
        let code = github.start_sign_in().unwrap();
        assert_eq!(code.user_code, "AB-CD");
        let first = requests.recv().unwrap();
        assert!(first.starts_with("POST /login/device/code"), "{first}");
        assert!(first.contains("client_id=Ov23liQbIFt9vqboIA0x"), "{first}");
        assert!(first.contains("scope=repo+workflow"), "{first}");
        let polls = [
            SignIn::Waiting,
            SignIn::SlowDown(10),
            SignIn::Token("t1".to_owned()),
        ];
        for expected in polls {
            assert_eq!(github.poll_sign_in(&code).unwrap(), expected);
        }
        let poll = requests.iter().nth(2).unwrap();
        assert!(poll.contains("device_code=d1"), "{poll}");
    }

    #[test]
    fn a_send_makes_one_commit_on_the_commit_sent_last() {
        let (github, requests) = stand_in(vec![
            (200, r#"{"object":{"sha":"h1"}}"#),
            (200, r#"{"sha":"h1","tree":{"sha":"t0"}}"#),
            (201, r#"{"sha":"b1"}"#),
            (201, r#"{"sha":"t1"}"#),
            (201, r#"{"sha":"c1"}"#),
            (200, r#"{"object":{"sha":"c1"}}"#),
        ]);
        let sent = github.send("t1", &repository(), Some("h1"), &files(), "Update the bot");
        assert_eq!(sent.unwrap(), Sent::Commit("c1".to_owned()));
        let requests: Vec<String> = requests.iter().take(6).collect();
        let lines: Vec<&str> = requests
            .iter()
            .map(|r| r.split(" token=").next().unwrap())
            .collect();
        assert_eq!(
            lines,
            [
                "GET /repos/ann/my%20bot/git/ref/heads/main",
                "GET /repos/ann/my%20bot/git/commits/h1",
                "POST /repos/ann/my%20bot/git/blobs",
                "POST /repos/ann/my%20bot/git/trees",
                "POST /repos/ann/my%20bot/git/commits",
                "PATCH /repos/ann/my%20bot/git/refs/heads/main",
            ]
        );
        assert!(requests.iter().all(|r| r.contains("token=true")));
        assert!(
            requests[2].contains(r#""content":"/wAB""#),
            "{}",
            requests[2]
        );
        assert!(
            requests[3].contains(r#""content":"schema = 1\n""#),
            "{}",
            requests[3]
        );
        assert!(requests[3].contains(r#""sha":"b1""#), "{}", requests[3]);
        assert!(!requests[3].contains("base_tree"), "{}", requests[3]);
        assert!(
            requests[4].contains(r#""parents":["h1"]"#),
            "{}",
            requests[4]
        );
        assert!(requests[5].contains(r#""force":false"#), "{}", requests[5]);
    }

    #[test]
    fn a_send_never_overwrites_commits_sent_from_elsewhere() {
        // The branch moved since the last send.
        let (github, requests) = stand_in(vec![(200, r#"{"object":{"sha":"other"}}"#)]);
        let sent = github.send("t1", &repository(), Some("h1"), &files(), "x");
        assert!(matches!(sent, Err(Error::Changed)), "{sent:?}");
        assert_eq!(requests.iter().count(), 1);
        // It moved during the send.
        let (github, _) = stand_in(vec![
            (200, r#"{"object":{"sha":"h1"}}"#),
            (200, r#"{"tree":{"sha":"t0"}}"#),
            (201, r#"{"sha":"b1"}"#),
            (201, r#"{"sha":"t1"}"#),
            (201, r#"{"sha":"c1"}"#),
            (422, r#"{"message":"Update is not a fast forward"}"#),
        ]);
        let sent = github.send("t1", &repository(), Some("h1"), &files(), "x");
        assert!(matches!(sent, Err(Error::Changed)), "{sent:?}");
        // A repository with commits is never taken as empty.
        let (github, _) = stand_in(vec![
            (200, r#"{"object":{"sha":"h1"}}"#),
            (
                200,
                r#"{"sha":"h1","parents":[{"sha":"h0"}],"tree":{"sha":"t0"}}"#,
            ),
        ]);
        let sent = github.send("t1", &repository(), None, &files(), "x");
        assert!(matches!(sent, Err(Error::Changed)), "{sent:?}");
    }

    /// A renamed repository answers with a redirect, and a deleted one is not found: the
    /// user is told so, not that it has commits from elsewhere.
    #[test]
    fn a_repository_that_is_gone_is_not_one_with_other_commits() {
        for answer in [
            (404, r#"{"message":"Not Found"}"#),
            (301, r#"{"message":"Moved Permanently"}"#),
        ] {
            let (github, _) = stand_in(vec![answer]);
            let sent = github.send("t1", &repository(), Some("h1"), &files(), "x");
            assert!(matches!(sent, Err(Error::Missing)), "{sent:?}");
        }
    }

    /// A poll that did not reach GitHub, or found it down, does not end a sign-in.
    #[test]
    fn a_failure_that_may_pass_is_told_apart() {
        let api = |status| Error::Api {
            status,
            message: String::new(),
        };
        assert!(Error::Network(String::new()).may_pass());
        assert!(api(502).may_pass());
        assert!(!api(422).may_pass() && !Error::SignedOut.may_pass());
    }

    #[test]
    fn an_unchanged_project_makes_no_commit_and_an_empty_repository_gets_one_first() {
        let text: BTreeMap<String, Vec<u8>> =
            [(".gitignore".to_owned(), b"target/\n".to_vec())].into();
        let (github, requests) = stand_in(vec![
            (409, r#"{"message":"Git Repository is empty."}"#),
            (201, r#"{"commit":{"sha":"c0"}}"#),
            (200, r#"{"tree":{"sha":"t0"}}"#),
            (201, r#"{"sha":"t0"}"#),
        ]);
        let sent = github.send("t1", &repository(), None, &text, "First");
        assert_eq!(sent.unwrap(), Sent::Unchanged("c0".to_owned()));
        let put = requests.iter().nth(1).unwrap();
        assert!(
            put.starts_with("PUT /repos/ann/my%20bot/contents/.gitignore"),
            "{put}"
        );
        assert!(put.contains(r#""content":"dGFyZ2V0Lwo=""#), "{put}");
    }

    #[test]
    fn a_revoked_token_signs_out_and_repositories_are_listed() {
        let (github, _) = stand_in(vec![(401, r#"{"message":"Bad credentials"}"#)]);
        assert!(matches!(github.user("t1"), Err(Error::SignedOut)));
        let (github, requests) = stand_in(vec![(
            200,
            r#"[{"full_name":"ann/a","default_branch":"main","html_url":"u","private":false,"permissions":{"push":true}},
                {"full_name":"bob/b","default_branch":"dev","html_url":"v","private":true,"permissions":{"push":false}}]"#,
        )]);
        let repositories = github.repositories("t1").unwrap();
        assert_eq!(repositories.len(), 1);
        assert_eq!(repositories[0].full_name, "ann/a");
        assert!(
            requests
                .recv()
                .unwrap()
                .starts_with("GET /user/repos?per_page=100")
        );
        let (github, requests) = stand_in(vec![(
            201,
            r#"{"full_name":"ann/bot","default_branch":"main","html_url":"w","private":true}"#,
        )]);
        let made = github.create_repository("t1", "bot", true).unwrap();
        assert_eq!(made.default_branch, "main");
        let request = requests.recv().unwrap();
        assert!(request.contains(r#""auto_init":true"#), "{request}");
        assert!(request.contains(r#""private":true"#), "{request}");
    }

    /// A send to an empty repository that failed after its `.gitignore` commit goes on
    /// from it; a lone commit of someone else's is not overwritten.
    #[test]
    fn a_send_that_failed_partway_goes_on_from_its_first_commit() {
        let (github, requests) = stand_in(vec![
            (200, r#"{"object":{"sha":"c0"}}"#),
            (200, r#"{"sha":"c0","parents":[],"tree":{"sha":"t0"}}"#),
            (200, r#"{"sha":"t0","tree":[{"path":".gitignore"}]}"#),
            (200, r#"{"sha":"c0","parents":[],"tree":{"sha":"t0"}}"#),
            (201, r#"{"sha":"b1"}"#),
            (201, r#"{"sha":"t1"}"#),
            (201, r#"{"sha":"c1"}"#),
            (200, r#"{"object":{"sha":"c1"}}"#),
        ]);
        let sent = github
            .send("t1", &repository(), None, &files(), "Send")
            .unwrap();
        assert_eq!(sent, Sent::Commit("c1".to_owned()));
        let all: Vec<String> = requests.try_iter().collect();
        assert!(
            !all.iter().any(|r| r.contains("contents/.gitignore")),
            "{all:?}"
        );

        let (github, _) = stand_in(vec![
            (200, r#"{"object":{"sha":"c0"}}"#),
            (200, r#"{"sha":"c0","parents":[],"tree":{"sha":"t0"}}"#),
            (200, r#"{"sha":"t0","tree":[{"path":"README.md"}]}"#),
        ]);
        let sent = github.send("t1", &repository(), None, &files(), "Send");
        assert!(matches!(sent, Err(Error::Changed)), "{sent:?}");
    }

    /// A send to a real repository makes a commit, a second one finds nothing new, and
    /// one from a stale commit is refused.
    #[test]
    #[ignore = "needs RUSTBOT_GITHUB_TEST_TOKEN and RUSTBOT_GITHUB_TEST_REPO (owner/name), whose files it replaces"]
    fn a_real_github_takes_a_send() {
        let token = std::env::var("RUSTBOT_GITHUB_TEST_TOKEN").unwrap();
        let name = std::env::var("RUSTBOT_GITHUB_TEST_REPO").unwrap();
        let github = Github::default();
        eprintln!("signed in as {}", github.user(&token).unwrap());
        let repository = github
            .repositories(&token)
            .unwrap()
            .into_iter()
            .find(|r| r.full_name == name)
            .expect("the test repository, with push rights");
        let head = github.head(&token, &repository).unwrap();
        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_secs();
        let files: BTreeMap<String, Vec<u8>> = [
            (".gitignore".to_owned(), b"target/\n.env\n".to_vec()),
            (
                "README.md".to_owned(),
                format!("Sent by a test at {stamp}.\n").into_bytes(),
            ),
            ("data/bytes.bin".to_owned(), vec![0xff, 0, 1]),
        ]
        .into();
        let sent = github.send(&token, &repository, head.as_deref(), &files, "test: a send");
        let Ok(Sent::Commit(commit)) = sent else {
            panic!("{sent:?}");
        };
        eprintln!("sent {commit}");
        let again = github.send(&token, &repository, Some(&commit), &files, "test: again");
        assert_eq!(again.unwrap(), Sent::Unchanged(commit.clone()));
        let stale = github.send(&token, &repository, head.as_deref(), &files, "test: stale");
        assert!(matches!(stale, Err(Error::Changed)), "{stale:?}");
        assert_eq!(github.head(&token, &repository).unwrap(), Some(commit));
    }

    /// A secret is sealed for the repository's key, which alone opens it.
    #[test]
    fn a_secret_is_sealed_for_the_repository_s_key() {
        use crypto_box::SecretKey;
        let secret = SecretKey::generate(&mut crypto_box::aead::OsRng);
        let public = super::base64(secret.public_key().as_bytes());
        let answer = format!(r#"{{"key_id":"k1","key":"{public}"}}"#);
        let answer: &'static str = Box::leak(answer.into_boxed_str());
        let (github, requests) = stand_in(vec![(200, answer), (201, "")]);
        github
            .set_secret("t1", &repository(), "DISCORD_TOKEN", "bot-token")
            .unwrap();
        let requests: Vec<String> = requests.iter().take(2).collect();
        assert!(requests[0].starts_with("GET /repos/ann/my%20bot/actions/secrets/public-key"));
        assert!(requests[1].starts_with("PUT /repos/ann/my%20bot/actions/secrets/DISCORD_TOKEN"));
        let body: serde_json::Value =
            serde_json::from_str(requests[1].split_once(" token=true ").unwrap().1).unwrap();
        assert_eq!(body["key_id"], "k1");
        let sealed = super::unbase64(body["encrypted_value"].as_str().unwrap()).unwrap();
        assert_eq!(secret.unseal(&sealed).unwrap(), b"bot-token");
        assert!(!requests[1].contains("bot-token"));
    }

    #[test]
    fn base64_and_paths_are_encoded() {
        for (bytes, text) in [
            ("", ""),
            ("f", "Zg=="),
            ("fo", "Zm8="),
            ("foo", "Zm9v"),
            ("foob", "Zm9vYg=="),
        ] {
            assert_eq!(super::base64(bytes.as_bytes()), text);
            assert_eq!(super::unbase64(text).unwrap(), bytes.as_bytes());
        }
        assert_eq!(super::path_parts("ann/my bot"), "ann/my%20bot");
        assert_eq!(super::path_parts("release/1.0"), "release/1.0");
    }
}
