use crate::support::{self, Browser, Reply};
use serde_json::{json, Value};
use std::{
    io::Write,
    process::{Command, Stdio},
    time::{SystemTime, UNIX_EPOCH},
};
use uuid::Uuid;

pub struct Totp {
    pub id: Uuid,
    seed: Vec<u8>,
}

fn auth(access: &str, method: &str, path: &str, body: Option<&Value>) -> Reply {
    let origin = std::env::var("LIVEVENTAS_TEST_AUTH_URL").expect("Ejecutar cargo xtask test-auth");
    assert!(matches!(
        origin.as_str(),
        "http://127.0.0.1:54321" | "http://127.0.0.1:54341"
    ));
    let key = std::env::var("LIVEVENTAS_TEST_AUTH_KEY").expect("Clave publicable local de fixture");
    support::request(
        &format!("{origin}/auth/v1{path}"),
        method,
        &[
            ("apikey", key),
            ("Authorization", format!("Bearer {access}")),
            ("Content-Type", "application/json".into()),
        ],
        body,
    )
}

impl Totp {
    pub fn enroll(browser: &Browser) -> Self {
        let access = &browser.cookies["__Host-lv_access"];
        let reply = auth(
            access,
            "POST",
            "/factors",
            Some(&json!({"factor_type":"totp"})),
        );
        assert_eq!(
            reply.status, 200,
            "Auth debe admitir el registro TOTP en local"
        );
        let mut bits = 0;
        let mut packed = 0_u16;
        let mut seed = Vec::new();
        for byte in reply.body["totp"]["secret"]
            .as_str()
            .expect("Semilla de fixture")
            .bytes()
        {
            let digit = match byte {
                b'A'..=b'Z' => byte - b'A',
                b'2'..=b'7' => byte - b'2' + 26,
                b'=' => break,
                _ => panic!("Base32 inválido"),
            };
            packed = (packed << 5) | u16::from(digit);
            bits += 5;
            if bits >= 8 {
                bits -= 8;
                seed.push((packed >> bits) as u8);
                packed &= (1 << bits) - 1;
            }
        }
        let factor = Totp {
            id: serde_json::from_value(reply.body["id"].clone()).unwrap(),
            seed,
        };
        let root = format!("/factors/{}", factor.id);
        let challenge = auth(
            access,
            "POST",
            &format!("{root}/challenge"),
            Some(&json!({})),
        );
        assert_eq!(challenge.status, 200, "Auth debe iniciar el desafío");
        let challenge = &challenge.body["id"];
        let verified = auth(
            access,
            "POST",
            &format!("{root}/verify"),
            Some(&json!({"code":factor.code(),"challenge_id":challenge})),
        );
        assert_eq!(
            verified.status, 200,
            "Auth debe verificar el TOTP sintético"
        );
        factor
    }

    pub fn code(&self) -> String {
        let counter = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_secs()
            / 30;
        // RFC 6238 para un autenticador sintético. OpenSSL lee bytes por stdin.
        let mut inner = [0x36; 64];
        let mut outer = [0x5c; 64];
        for (index, byte) in self.seed.iter().enumerate() {
            inner[index] ^= byte;
            outer[index] ^= byte;
        }
        let inner = sha1(&[&inner, &counter.to_be_bytes()]);
        let mac = sha1(&[&outer, &inner]);
        let offset = (mac[19] & 0xf) as usize;
        let number = u32::from_be_bytes(mac[offset..offset + 4].try_into().unwrap()) & 0x7fff_ffff;
        format!("{:06}", number % 1_000_000)
    }
}

fn sha1(chunks: &[&[u8]]) -> [u8; 20] {
    let mut process = Command::new("openssl")
        .args(["dgst", "-sha1", "-binary"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let mut input = process.stdin.take().unwrap();
    for chunk in chunks {
        input.write_all(chunk).unwrap();
    }
    drop(input);
    let output = process.wait_with_output().unwrap();
    assert!(output.status.success(), "Cálculo TOTP de fixture falló");
    output.stdout.try_into().unwrap()
}
