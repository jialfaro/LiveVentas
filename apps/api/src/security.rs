//! Reglas puras del límite HTTP; ningún token se registra en logs.
use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine};
use hmac::{KeyInit, Mac};
use sha2::Sha256;

fn nonce_valid(value: &str) -> bool {
    value.len() == 64 && value.bytes().all(|b| b.is_ascii_hexdigit())
}

pub fn csrf_token(secret: &str, nonce: &str) -> Option<String> {
    if !nonce_valid(secret) || !nonce_valid(nonce) {
        return None;
    }
    let mut mac = hmac::Hmac::<Sha256>::new_from_slice(secret.as_bytes()).ok()?;
    mac.update(b"liveventas:csrf:v1:");
    mac.update(nonce.as_bytes());
    Some(URL_SAFE_NO_PAD.encode(mac.finalize().into_bytes()))
}

pub fn verify_csrf(
    secret: &str,
    nonce: &str,
    token: &str,
    origin: Option<&str>,
    expected: &str,
) -> bool {
    if origin != Some(expected) || !nonce_valid(secret) || !nonce_valid(nonce) {
        return false;
    }
    let Ok(bytes) = URL_SAFE_NO_PAD.decode(token) else {
        return false;
    };
    let Ok(mut mac) = hmac::Hmac::<Sha256>::new_from_slice(secret.as_bytes()) else {
        return false;
    };
    mac.update(b"liveventas:csrf:v1:");
    mac.update(nonce.as_bytes());
    mac.verify_slice(&bytes).is_ok()
}

pub fn cookie(header: Option<&str>, name: &str) -> Result<Option<String>, &'static str> {
    let Some(header) = header else {
        return Ok(None);
    };
    if header.len() > 12288 || header.bytes().any(|b| b.is_ascii_control()) {
        return Err("Cookie inválida");
    }
    let mut found = None;
    for pair in header.split(';') {
        let Some((key, value)) = pair.trim().split_once('=') else {
            continue;
        };
        if key != name {
            continue;
        }
        if found.is_some()
            || value.len() > 3800
            || !value
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
        {
            return Err("Cookie inválida");
        }
        found = Some(value.to_owned());
    }
    Ok(found)
}

pub fn set_cookie(name: &str, value: &str, max_age: u64) -> Result<String, &'static str> {
    if !["__Host-lv_access", "__Host-lv_refresh", "__Host-lv_csrf"].contains(&name)
        || value.len() > 3800
        || !value
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
    {
        return Err("Cookie inválida");
    }
    Ok(format!(
        "{name}={value}; Path=/; Secure; HttpOnly; SameSite=Strict; Max-Age={max_age}"
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn csrf_requires_origin_and_nonce_bound_mac() {
        let secret = "a".repeat(64);
        let nonce = "f".repeat(64);
        let token = csrf_token(&secret, &nonce).unwrap();
        assert!(verify_csrf(
            &secret,
            &nonce,
            &token,
            Some("https://localhost:8788"),
            "https://localhost:8788"
        ));
        for origin in [
            None,
            Some("null"),
            Some("https://evil.test"),
            Some("https://localhost:8788.evil.test"),
        ] {
            assert!(!verify_csrf(
                &secret,
                &nonce,
                &token,
                origin,
                "https://localhost:8788"
            ));
        }
        assert!(!verify_csrf(
            &secret,
            &"b".repeat(64),
            &token,
            Some("https://localhost:8788"),
            "https://localhost:8788"
        ));
        assert!(!verify_csrf(
            &secret,
            &nonce,
            "bad",
            Some("https://localhost:8788"),
            "https://localhost:8788"
        ));
        assert!(csrf_token("short", &nonce).is_none());
    }

    #[test]
    fn rejects_cookie_ambiguity_injection_and_excess_size() {
        assert_eq!(
            cookie(
                Some("other=x; __Host-lv_access=abc.def_1-2"),
                "__Host-lv_access"
            )
            .unwrap(),
            Some("abc.def_1-2".into())
        );
        assert!(cookie(
            Some("__Host-lv_access=a; __Host-lv_access=b"),
            "__Host-lv_access"
        )
        .is_err());
        assert!(cookie(Some("__Host-lv_access=a\r\nInjected:x"), "__Host-lv_access").is_err());
        assert!(cookie(
            Some(&format!("__Host-lv_access={}", "x".repeat(3801))),
            "__Host-lv_access"
        )
        .is_err());
        let header = set_cookie("__Host-lv_access", "abc", 60).unwrap();
        for flag in [
            "Secure",
            "HttpOnly",
            "SameSite=Strict",
            "Path=/",
            "Max-Age=60",
        ] {
            assert!(header.contains(flag));
        }
        assert!(!header.contains("Domain="));
    }
}
