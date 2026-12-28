use super::*;
use std::time::{Duration, Instant};

pub(super) enum Request<'a> {
    Device(&'a str),
    Poll(&'a str, &'a str),
    Refresh(&'a str, &'a str),
    User(&'a str),
    Repos(&'a str, u16),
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
        let get = |path: &str, token: &str| {
            let header = Zeroizing::new(format!("Bearer {token}"));
            let mut auth =
                ureq::http::HeaderValue::from_str(&header).map_err(|_| Error::Invalid)?;
            auth.set_sensitive(true);
            Ok::<_, Error>(
                agent
                    .get(format!("https://api.github.com/{path}"))
                    .header("Accept", "application/vnd.github+json")
                    .header("X-GitHub-Api-Version", "2026-03-10")
                    .header("Authorization", auth),
            )
        };
        let mut r = match request {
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
            Request::User(t) => get("user", t)?.call(),
            Request::Repos(t, page) => get(
                &format!("user/repos?per_page=30&sort=full_name&page={page}"),
                t,
            )?
            .call(),
        }
        .map_err(|e| {
            if matches!(e, ureq::Error::Timeout(_)) {
                Error::Timeout
            } else {
                Error::Network
            }
        })?;
        status(
            r.status().as_u16(),
            r.headers()
                .get("x-ratelimit-remaining")
                .is_some_and(|s| s == "0")
                || r.headers().contains_key("retry-after"),
        )?;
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
