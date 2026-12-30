use super::*;
use std::time::{Duration, Instant};

pub(super) enum Request<'a> {
    Definition(&'a str, String),
    Download(&'a str, String, usize),
    Upload(&'a str, String, &'a [u8]),
    Pull(&'a str, pulls::Call<'a>),
    Submit(&'a str, &'a Publication),
    Device(&'a str),
    Poll(&'a str, &'a str),
    Refresh(&'a str, &'a str),
    User(&'a str),
    Repos(&'a str, u16, &'a mut PageInfo),
    Repository(&'a str, &'a str),
}
pub(super) trait Http {
    fn send(&self, request: Request<'_>) -> Result<Zeroizing<Vec<u8>>>;
}
pub(super) struct Github;
const TOKEN: &str = "https://github.com/login/oauth/access_token";

fn status(code: u16, limited: bool) -> Result<()> {
    match code {
        200 => Ok(()),
        401 => Err(Error::Invalid),
        429 => Err(Error::Rate),
        403 if limited => Err(Error::Rate),
        403 | 404 => Err(Error::Denied),
        500.. => Err(Error::Network),
        _ => Err(Error::Response),
    }
}

impl Http for Github {
    fn send(&self, request: Request<'_>) -> Result<Zeroizing<Vec<u8>>> {
        let agent = ureq::Agent::config_builder()
            .timeout_global(Some(Duration::from_secs(15)))
            .timeout_connect(Some(Duration::from_secs(6)))
            .http_status_as_error(false)
            .max_redirects(0)
            .proxy(None)
            .user_agent("Flux-Desktop/0.1")
            .build()
            .new_agent();
        let post = |url: &str| agent.post(url).header("Accept", "application/json");
        let bearer = |token: &str| {
            let header = Zeroizing::new(format!("Bearer {token}"));
            let mut auth =
                ureq::http::HeaderValue::from_str(&header).map_err(|_| Error::Invalid)?;
            auth.set_sensitive(true);
            Ok::<_, Error>(auth)
        };
        let get = |path: &str, token: &str| {
            let auth = bearer(token)?;
            Ok::<_, Error>(
                agent
                    .get(format!("https://api.github.com/{path}"))
                    .header("Accept", "application/vnd.github+json")
                    .header("X-GitHub-Api-Version", "2026-03-10")
                    .header("Authorization", auth),
            )
        };
        let mut page_info = None;
        let mut expected = 200;
        let mut accepted = false;
        let response = match request {
            Request::Definition(token, path) => agent
                .get(format!("https://api.github.com/{path}"))
                .header("Accept", "application/vnd.github.raw+json")
                .header("X-GitHub-Api-Version", "2026-03-10")
                .header("Authorization", bearer(token)?)
                .call(),
            Request::Upload(token, path, bytes) => {
                expected = 201;
                agent
                    .post(format!("https://uploads.github.com/{path}"))
                    .header("Authorization", bearer(token)?)
                    .header("X-GitHub-Api-Version", "2026-03-10")
                    .header("Content-Type", "application/octet-stream")
                    .send(bytes)
            }
            Request::Download(token, path, limit) => {
                let mut response = agent
                    .get(format!("https://api.github.com/{path}"))
                    .header("Accept", "application/octet-stream")
                    .header("X-GitHub-Api-Version", "2026-03-10")
                    .header("Authorization", bearer(token)?)
                    .call()
                    .map_err(|_| Error::Network)?;
                if response.status().as_u16() == 302 {
                    let target = response
                        .headers()
                        .get("location")
                        .and_then(|v| v.to_str().ok())
                        .ok_or(Error::Transfer)?;
                    let dest = delivery::destination(target)?;
                    let anonymous = ureq::Agent::config_builder()
                        .timeout_global(Some(Duration::from_secs(30)))
                        .max_redirects(0)
                        .http_status_as_error(false)
                        .proxy(None)
                        .build()
                        .new_agent();
                    response = anonymous
                        .get(dest.as_str())
                        .call()
                        .map_err(|_| Error::Transfer)?;
                }
                status(response.status().as_u16(), false)?;
                return response
                    .body_mut()
                    .with_config()
                    .limit(limit as u64)
                    .read_to_vec()
                    .map(Zeroizing::new)
                    .map_err(|_| Error::Transfer);
            }
            Request::Pull(t, call) => {
                page_info = Some(call.info);
                if let Some((verb, body)) = call.payload {
                    use pulls::Verb;
                    let url = format!("https://api.github.com/{}", call.path);
                    let builder = match verb {
                        Verb::Rerun | Verb::CancelRun => {
                            expected = if matches!(verb, Verb::Rerun) {
                                201
                            } else {
                                202
                            };
                            accepted = true;
                            agent.post(url)
                        }
                        Verb::Post => {
                            expected = if call.path.ends_with("/reviews") {
                                200
                            } else {
                                201
                            };
                            agent.post(url)
                        }
                        Verb::Patch => agent.patch(url),
                        Verb::Put => agent.put(url),
                        Verb::Graph | Verb::GenerateNotes => agent.post(url),
                    };
                    builder
                        .header("Authorization", bearer(t)?)
                        .header("X-GitHub-Api-Version", "2026-03-10")
                        .header("Accept", "application/vnd.github+json")
                        .header("Content-Type", "application/json")
                        .send(body.to_string().as_bytes())
                } else {
                    get(&call.path, t)?.call()
                }
            }
            Request::Submit(t, p) => {
                let (path, body) = match &p.source {
                    Source::Empty(_) => {
                        expected = 201;
                        (
                            "user/repos".to_owned(),
                            serde_json::json!({"name":p.name,"private":p.private,"auto_init":false}),
                        )
                    }
                    Source::Fork { full_name, .. } => {
                        expected = 202;
                        (
                            format!("repos/{full_name}/forks"),
                            serde_json::json!({"name":p.name}),
                        )
                    }
                };
                agent
                    .post(format!("https://api.github.com/{path}"))
                    .header("Authorization", bearer(t)?)
                    .header("X-GitHub-Api-Version", "2026-03-10")
                    .header("Accept", "application/vnd.github+json")
                    .header("Content-Type", "application/json")
                    .send(body.to_string().as_bytes())
            }

            Request::Device(id) => {
                post("https://github.com/login/device/code").send_form([("client_id", id)])
            }
            Request::Poll(id, code) => post(TOKEN).send_form([
                ("client_id", id),
                ("device_code", code),
                ("grant_type", "urn:ietf:params:oauth:grant-type:device_code"),
            ]),
            Request::Refresh(id, token) => post(TOKEN).send_form([
                ("client_id", id),
                ("refresh_token", token),
                ("grant_type", "refresh_token"),
            ]),
            Request::Repository(t, name) => get(&format!("repos/{name}"), t)?.call(),
            Request::User(t) => get("user", t)?.call(),
            Request::Repos(t, page, info) => {
                page_info = Some(info);
                get(
                    &format!("user/repos?per_page=30&sort=full_name&page={page}"),
                    t,
                )?
                .call()
            }
        };
        let mut r = response.map_err(|e| {
            if matches!(e, ureq::Error::Timeout(_)) {
                Error::Timeout
            } else {
                Error::Network
            }
        })?;
        if let Some(info) = page_info {
            info.next = r
                .headers()
                .get_all("link")
                .iter()
                .filter_map(|h| h.to_str().ok())
                .any(has_next);
            info.remaining = r
                .headers()
                .get("x-ratelimit-remaining")
                .and_then(|h| h.to_str().ok()?.parse().ok());
            info.reset = r
                .headers()
                .get("x-ratelimit-reset")
                .and_then(|h| h.to_str().ok()?.parse().ok());
        }
        let code = r.status().as_u16();
        if matches!(code, 403 | 429) {
            let number = |key: &str| r.headers().get(key)?.to_str().ok()?.parse::<u64>().ok();
            if let Some(seconds) = number("retry-after").or_else(|| {
                if number("x-ratelimit-remaining")? != 0 {
                    return None;
                }
                Some(number("x-ratelimit-reset")?.saturating_sub(now().ok()?))
            }) {
                return Err(Error::Retry(seconds.max(1)));
            }
        }
        if matches!(code, 405 | 409 | 422) {
            return Err(Error::Rejected);
        }
        if (200..300).contains(&code) && code != expected {
            return Err(Error::Response);
        }
        status(
            if code == expected { 200 } else { code },
            r.headers()
                .get("x-ratelimit-remaining")
                .is_some_and(|s| s == "0")
                || r.headers().contains_key("retry-after"),
        )?;
        if accepted {
            return Ok(Zeroizing::new(b"{}".to_vec()));
        }
        r.body_mut()
            .with_config()
            .limit(1024 * 1024)
            .read_to_vec()
            .map(Zeroizing::new)
            .map_err(|_| Error::Response)
    }
}
#[derive(Deserialize)]
struct Device {
    device_code: String,
    user_code: String,
    verification_uri: String,
    interval: u64,
    expires_in: u64,
}
#[derive(Deserialize)]
struct Failure {
    error: String,
}
fn grant(raw: &[u8], interval: &mut u64) -> Result<Option<Grant>> {
    if let Ok(f) = serde_json::from_slice::<Failure>(raw) {
        return match f.error.as_str() {
            "authorization_pending" => Ok(None),
            "slow_down" => {
                *interval = interval.saturating_add(5);
                Ok(None)
            }
            "access_denied" => Err(Error::Denied),
            "expired_token" => Err(Error::Expired),
            "incorrect_client_credentials" | "device_flow_disabled" => Err(Error::Configuration),
            _ => Err(Error::Invalid),
        };
    }
    let mut g: Grant = decode(raw)?;
    if g.access_token.is_empty() || !g.access_token.bytes().all(|b| b.is_ascii_graphic()) {
        return Err(Error::Invalid);
    }
    g.issued = now()?;
    Ok(Some(g))
}
pub(super) fn refresh(h: &dyn Http, client: &str, token: &str) -> Result<Grant> {
    grant(&h.send(Request::Refresh(client, token))?, &mut 0)?.ok_or(Error::Invalid)
}
pub(super) fn authorize(
    h: &dyn Http,
    client: &str,
    c: &Cancel,
    display: impl FnOnce(String),
) -> Result<Grant> {
    let d: Device = decode(&h.send(Request::Device(client))?)?;
    let code = Zeroizing::new(d.device_code);
    check(c)?;
    if d.verification_uri != VERIFY
        || !(1..=900).contains(&d.expires_in)
        || !(1..=60).contains(&d.interval)
        || code.is_empty()
        || !(6..=16).contains(&d.user_code.len())
        || !d
            .user_code
            .bytes()
            .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit() || b == b'-')
    {
        return Err(Error::Response);
    }
    let deadline = Instant::now() + Duration::from_secs(d.expires_in);
    display(d.user_code);
    let mut interval = d.interval;
    loop {
        let next = Instant::now() + Duration::from_secs(interval);
        while Instant::now() < next {
            check(c)?;
            if Instant::now() >= deadline {
                return Err(Error::Expired);
            }
            std::thread::sleep(Duration::from_millis(100));
        }
        check(c)?;
        if Instant::now() >= deadline {
            return Err(Error::Expired);
        }
        let reply = h.send(Request::Poll(client, &code))?;
        check(c)?;
        if Instant::now() >= deadline {
            return Err(Error::Expired);
        }
        if let Some(g) = grant(&reply, &mut interval)? {
            return Ok(g);
        }
    }
}
#[cfg(test)]
#[test]
fn provider_errors() {
    let mut delay = 5;
    for (code, expected) in [
        ("authorization_pending", None),
        ("slow_down", None),
        ("expired_token", Some(Error::Expired)),
        ("access_denied", Some(Error::Denied)),
    ] {
        assert_eq!(
            grant(format!(r#"{{"error":"{code}"}}"#).as_bytes(), &mut delay).err(),
            expected
        )
    }
    assert_eq!(delay, 10);
    for (code, e) in [
        (301, Error::Response),
        (401, Error::Invalid),
        (403, Error::Rate),
        (429, Error::Rate),
        (503, Error::Network),
    ] {
        assert_eq!(status(code, true), Err(e))
    }
}

// Use the relation only. The request path and page number are always constructed locally.
fn has_next(value: &str) -> bool {
    value.split(',').any(|link| {
        link.split(';')
            .skip(1)
            .any(|attr| attr.trim() == "rel=\"next\"")
    })
}
#[test]
fn page_relations() {
    assert!(has_next(
        "<https://api.github.com/user/repos?page=1>; rel=\"prev\", <https://api.github.com/user/repos?page=3>; rel=\"next\""
    ));
    assert!(!has_next(
        "<https://api.github.com/user/repos?page=1>; rel=\"prev\""
    ));
    assert!(!has_next("next"));
}
