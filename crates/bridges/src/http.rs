//! A HuangNotes server the user runs.

use std::fmt;
use std::time::Duration;

use async_trait::async_trait;
use huangnotes_remote::{Limits, Listing, Remote, RemoteError, RemoteObject, Result, valid_name};
use reqwest::header::{HeaderMap, LOCATION, RETRY_AFTER};
use reqwest::redirect::Policy;
use reqwest::{Client, RequestBuilder, Response, StatusCode, Url};
use serde::Deserialize;
use serde::de::DeserializeOwned;
use serde_json::json;

use crate::net::{allowance, is_loopback, is_private, is_untrusted};

const MAX_OBJECT: usize = 32 << 20;
/// Names in one delete request.
const BATCH: usize = 500;

pub struct HttpRemote {
    client: Client,
    /// `{base}/sync/v1`
    root: Url,
    token: String,
}

impl HttpRemote {
    pub fn new(base_url: &str, token: &str) -> Result<Self> {
        let mut root = parse(base_url)?;
        if let Ok(mut path) = root.path_segments_mut() {
            path.pop_if_empty().extend(["sync", "v1"]);
        }
        let mut client = Client::builder()
            .connect_timeout(Duration::from_secs(15))
            // A redirect could carry the token and the data to another host.
            .redirect(Policy::none())
            .user_agent(concat!("HuangNotes/", env!("CARGO_PKG_VERSION")));
        if root.scheme() == "http" {
            // Unencrypted requests stay in the user's network, so no proxy either.
            client = client.no_proxy();
        }
        let client =
            client.build().map_err(|error| RemoteError::Other(format!("Can't set up the connection: {error}.")))?;
        Ok(Self { client, root, token: token.trim().to_owned() })
    }

    fn url(&self, path: &[&str]) -> Url {
        let mut url = self.root.clone();
        if let Ok(mut segments) = url.path_segments_mut() {
            segments.extend(path);
        }
        url
    }

    fn host(&self) -> &str {
        self.root.authority()
    }

    /// Sends a request that moves about `bytes` and returns whatever comes back.
    async fn send(&self, request: RequestBuilder, bytes: usize) -> Result<Response> {
        let request = request.bearer_auth(&self.token).timeout(allowance(bytes));
        request.send().await.map_err(|error| self.failure(&error))
    }

    fn accepted(&self, answer: Response) -> Result<Response> {
        match answer.status() {
            status if status.is_success() => Ok(answer),
            status => Err(refusal(self.host(), status, answer.headers())),
        }
    }

    async fn body(&self, answer: Response) -> Result<Vec<u8>> {
        let body = self.accepted(answer)?.bytes().await;
        body.map(Into::into).map_err(|error| self.failure(&error))
    }

    async fn json<T: DeserializeOwned>(&self, answer: Response) -> Result<T> {
        let body = self.body(answer).await?;
        serde_json::from_slice(&body).map_err(|_| {
            let host = self.host();
            RemoteError::Other(format!("{host} answered, but not like a HuangNotes server. Check the address."))
        })
    }

    fn failure(&self, error: &reqwest::Error) -> RemoteError {
        let host = self.host();
        if is_untrusted(error) {
            return RemoteError::Other(format!(
                "This computer doesn't trust the certificate of {host}, so nothing was sent."
            ));
        }
        RemoteError::Offline(host.to_owned())
    }
}

fn parse(address: &str) -> Result<Url> {
    let url = Url::parse(address.trim()).ok().filter(|url| matches!(url.scheme(), "http" | "https"));
    let Some(mut url) = url else {
        return Err(RemoteError::Other(
            "Enter the full address of the server, for example https://notes.example.org.".into(),
        ));
    };
    let host = url.host_str().unwrap_or_default();
    if url.scheme() == "http" && !is_loopback(host) && !is_private(host) {
        return Err(RemoteError::Other(format!(
            "The address of {host} has to start with https://. With http:// anyone on the way \
             could read your access token, so that is for servers in your own network only."
        )));
    }
    url.set_query(None);
    url.set_fragment(None);
    let _ = url.set_username("");
    let _ = url.set_password(None);
    Ok(url)
}

fn refusal(host: &str, status: StatusCode, headers: &HeaderMap) -> RemoteError {
    let header = |name| headers.get(name).and_then(|value| value.to_str().ok()).map(str::trim);
    let pause = header(RETRY_AFTER).and_then(|seconds| seconds.parse().ok());
    match (status, pause) {
        (StatusCode::UNAUTHORIZED, _) => RemoteError::SignedOut(format!(
            "{host} doesn't accept the access token. Connect to it again with a new one."
        )),
        (StatusCode::TOO_MANY_REQUESTS | StatusCode::SERVICE_UNAVAILABLE, Some(seconds)) => RemoteError::Wait(seconds),
        (StatusCode::TOO_MANY_REQUESTS, None) => RemoteError::Wait(60),
        (StatusCode::NOT_FOUND, _) => {
            RemoteError::Other(format!("There is no HuangNotes server at {host}. Check the address."))
        }
        (StatusCode::PAYLOAD_TOO_LARGE, _) => RemoteError::Other(format!(
            "{host} refused an upload because of its size. If a proxy stands in front of the \
             server, let it accept {} MB.",
            MAX_OBJECT >> 20
        )),
        _ if status.is_server_error() => RemoteError::Offline(host.to_owned()),
        _ if status.is_redirection() => RemoteError::Other(format!(
            "{host} points to {}. Enter that address instead.",
            header(LOCATION).unwrap_or("another address")
        )),
        _ => RemoteError::Other(format!("{host} refused the request ({status}).")),
    }
}

/// Token left out.
impl fmt::Debug for HttpRemote {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("HttpRemote").field("root", &self.root.as_str()).finish_non_exhaustive()
    }
}

#[derive(Deserialize)]
struct Page {
    objects: Vec<RemoteObject>,
    cursor: Option<String>,
}

#[async_trait]
impl Remote for HttpRemote {
    fn limits(&self) -> Limits {
        Limits { max_object: MAX_OBJECT, push_interval: 5, poll_interval: 15, settle: 0 }
    }

    async fn list(&self, cursor: Option<&str>) -> Result<Listing> {
        let mut url = self.url(&["objects"]);
        if let Some(cursor) = cursor {
            url.query_pairs_mut().append_pair("after", cursor);
        }
        let answer = self.send(self.client.get(url), 0).await?;
        let mut page: Page = self.json(answer).await?;
        page.objects.retain(|object| valid_name(&object.name));
        Ok(Listing { objects: page.objects, cursor: page.cursor })
    }

    async fn put(&self, name: &str, body: Vec<u8>) -> Result<RemoteObject> {
        let size = body.len();
        let request = self.client.put(self.url(&["objects", name])).body(body);
        let answer = self.send(request, size).await?;
        self.json(answer).await
    }

    async fn get(&self, object: &RemoteObject) -> Result<Vec<u8>> {
        let request = self.client.get(self.url(&["objects", &object.name]));
        let answer = self.send(request, object.size as usize).await?;
        if answer.status() == StatusCode::NOT_FOUND {
            return Err(RemoteError::Missing(object.name.clone()));
        }
        self.body(answer).await
    }

    async fn delete(&self, objects: &[RemoteObject]) -> Result<()> {
        for batch in objects.chunks(BATCH) {
            let names: Vec<_> = batch.iter().map(|object| &object.name).collect();
            let request = self.client.post(self.url(&["delete"])).json(&json!({ "names": names }));
            self.accepted(self.send(request, 0).await?)?;
        }
        Ok(())
    }
}
