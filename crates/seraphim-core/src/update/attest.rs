//! Checks a release zip's build-provenance attestation, offline.
//!
//! CI attests each release zip with GitHub's `attest-build-provenance`: a Sigstore bundle
//! whose in-toto statement names the zip's SHA-256, signed with a short-lived key that
//! Sigstore's certificate authority (Fulcio) issued to this repository's workflow, and
//! logged in Sigstore's transparency log (Rekor). The bundle comes from GitHub's
//! attestations API; this checks it against Sigstore's public keys, built in:
//!
//! - the signing certificate was issued by Fulcio (its intermediate, under its root);
//! - to a GitHub-hosted run of this repository's `ci.yml`;
//! - the statement is signed by that certificate's key and names the zip: its SHA-256 and
//!   its file name, which has the version (an older release's zip, listed as a newer one,
//!   is refused);
//! - Rekor logged the signature (its signed entry timestamp checks) while the
//!   certificate was valid, and the log entry is this signature.
//!
//! A newer Rekor log (Ed25519, no signed entry timestamp) or new Fulcio keys are refused
//! until this is updated: the update is then downloaded from the site by hand.

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD as B64;
use p256::ecdsa::signature::Verifier as _;
use sha2::Digest as _;
use x509_cert::Certificate;
use x509_cert::der::{Decode as _, Encode as _};

/// Fulcio's intermediate certificate (sigstore-intermediate, valid 2022-04-13 to
/// 2031-10-05), from Sigstore's trusted root.
const FULCIO_INTERMEDIATE: &str = "MIICGjCCAaGgAwIBAgIUALnViVfnU0brJasmRkHrn/UnfaQwCgYIKoZIzj0EAwMwKjEVMBMGA1UEChMMc2lnc3RvcmUuZGV2MREwDwYDVQQDEwhzaWdzdG9yZTAeFw0yMjA0MTMyMDA2MTVaFw0zMTEwMDUxMzU2NThaMDcxFTATBgNVBAoTDHNpZ3N0b3JlLmRldjEeMBwGA1UEAxMVc2lnc3RvcmUtaW50ZXJtZWRpYXRlMHYwEAYHKoZIzj0CAQYFK4EEACIDYgAE8RVS/ysH+NOvuDZyPIZtilgUF9NlarYpAd9HP1vBBH1U5CV77LSS7s0ZiH4nE7Hv7ptS6LvvR/STk798LVgMzLlJ4HeIfF3tHSaexLcYpSASr1kS0N/RgBJz/9jWCiXno3sweTAOBgNVHQ8BAf8EBAMCAQYwEwYDVR0lBAwwCgYIKwYBBQUHAwMwEgYDVR0TAQH/BAgwBgEB/wIBADAdBgNVHQ4EFgQU39Ppz1YkEZb5qNjpKFWixi4YZD8wHwYDVR0jBBgwFoAUWMAeX5FFpWapesyQoZMi0CrFxfowCgYIKoZIzj0EAwMDZwAwZAIwPCsQK4DYiZYDPIaDi5HFKnfxXx6ASSVmERfsynYBiX2X6SJRnZU84/9DZdnFvvxmAjBOt6QpBlc4J/0DxvkTCqpclvziL6BCCPnjdlIB3Pu3BxsPmygUY7Ii2zbdCdliiow=";

/// Fulcio's root certificate (sigstore, valid 2021-10-07 to 2031-10-05): only the tests
/// use it, to show the intermediate above is the one it signed.
#[cfg(test)]
const FULCIO_ROOT: &str = "MIIB9zCCAXygAwIBAgIUALZNAPFdxHPwjeDloDwyYChAO/4wCgYIKoZIzj0EAwMwKjEVMBMGA1UEChMMc2lnc3RvcmUuZGV2MREwDwYDVQQDEwhzaWdzdG9yZTAeFw0yMTEwMDcxMzU2NTlaFw0zMTEwMDUxMzU2NThaMCoxFTATBgNVBAoTDHNpZ3N0b3JlLmRldjERMA8GA1UEAxMIc2lnc3RvcmUwdjAQBgcqhkjOPQIBBgUrgQQAIgNiAAT7XeFT4rb3PQGwS4IajtLk3/OlnpgangaBclYpsYBr5i+4ynB07ceb3LP0OIOZdxexX69c5iVuyJRQ+Hz05yi+UF3uBWAlHpiS5sh0+H2GHE7SXrk1EC5m1Tr19L9gg92jYzBhMA4GA1UdDwEB/wQEAwIBBjAPBgNVHRMBAf8EBTADAQH/MB0GA1UdDgQWBBRYwB5fkUWlZql6zJChkyLQKsXF+jAfBgNVHSMEGDAWgBRYwB5fkUWlZql6zJChkyLQKsXF+jAKBggqhkjOPQQDAwNpADBmAjEAj1nHeXZp+13NWBNa+EDsDP8G1WWg1tCMWP/WHPqpaVo0jhsweNFZgSs0eE7wYI4qAjEA2WB9ot98sIkoF3vZYdd3/VtWB5b9TNMea7Ix/stJ5TfcLLeABLE4BNJOsQ4vnBHJ";

/// Rekor's public key (rekor.sigstore.dev, ECDSA P-256), as a DER SubjectPublicKeyInfo.
const REKOR_KEY: &str = "MFkwEwYHKoZIzj0CAQYIKoZIzj0DAQcDQgAE2G2Y+2tabdTV5BcGiBIx0a9fAFwrkBbmLSGtks4L3qX6yYY0zufBnhC8Ur/iy55GhWP/9A/bY2LhC30M9+RYtw==";

/// Who issued the workflow's identity: GitHub Actions.
const ACTIONS_ISSUER: &str = "https://token.actions.githubusercontent.com";
/// The workflow that builds releases, under the repository's URL.
const WORKFLOW: &str = ".github/workflows/ci.yml@";

/// Fulcio's certificate extensions (1.3.6.1.4.1.57264.1.x), each a DER UTF8String.
const OID_ISSUER: &str = "1.3.6.1.4.1.57264.1.8";
const OID_BUILD_SIGNER: &str = "1.3.6.1.4.1.57264.1.9";
const OID_RUNNER: &str = "1.3.6.1.4.1.57264.1.11";
const OID_SOURCE_REPO: &str = "1.3.6.1.4.1.57264.1.12";
/// ecdsa-with-SHA384: how Fulcio's intermediate signs.
const OID_ECDSA_SHA384: &str = "1.2.840.10045.4.3.3";

/// Why an attestation was refused. Each is said to the user (the app maps it).
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum Refused {
    /// GitHub lists no attestation for the zip.
    #[error("no attestation listed")]
    Missing,
    /// It isn't a bundle this can read (or a part of it is missing).
    #[error("attestation unreadable")]
    Unreadable,
    /// Its certificate wasn't issued by Sigstore's Fulcio.
    #[error("certificate not issued by Fulcio")]
    NotFulcio,
    /// Its certificate is for another repository, workflow or runner.
    #[error("certificate for another builder")]
    OtherBuilder,
    /// The statement's signature doesn't check.
    #[error("bad signature")]
    BadSignature,
    /// The statement is about another file.
    #[error("attestation for another file")]
    OtherFile,
    /// No entry in Rekor's log that checks, or one from outside the certificate's time.
    #[error("not in the transparency log")]
    NotLogged,
}

/// Checks GitHub's attestations for the zip `name` with SHA-256 `sha256`, built by `repo`.
///
/// `json` answers `GET /repos/{repo}/attestations/sha256:{hex}`; `repo` is
/// "owner/name". One bundle that checks is enough; otherwise the first one's reason.
pub fn verify(json: &str, sha256: &str, name: &str, repo: &str) -> Result<(), Refused> {
    let answer: serde_json::Value = serde_json::from_str(json).map_err(|_why| Refused::Missing)?;
    let list = answer
        .get("attestations")
        .and_then(serde_json::Value::as_array)
        .filter(|l| !l.is_empty())
        .ok_or(Refused::Missing)?;
    let mut first = None;
    for a in list {
        let result = a
            .get("bundle")
            .ok_or(Refused::Unreadable)
            .and_then(|b| verify_bundle(b, sha256, name, repo));
        match result {
            Ok(()) => return Ok(()),
            Err(e) => {
                first.get_or_insert(e);
            }
        }
    }
    Err(first.unwrap_or(Refused::Missing))
}

fn text<'a>(v: &'a serde_json::Value, path: &[&str]) -> Result<&'a str, Refused> {
    path.iter()
        .try_fold(v, |v, k| v.get(k))
        .and_then(serde_json::Value::as_str)
        .ok_or(Refused::Unreadable)
}

fn b64(s: &str) -> Result<Vec<u8>, Refused> {
    B64.decode(s.trim()).map_err(|_why| Refused::Unreadable)
}

/// Lowercase hex.
fn hex(bytes: &[u8]) -> String {
    use std::fmt::Write as _;
    bytes.iter().fold(String::new(), |mut s, b| {
        let _ = write!(s, "{b:02x}");
        s
    })
}

/// One Sigstore bundle (`application/vnd.dev.sigstore.bundle…`).
fn verify_bundle(
    bundle: &serde_json::Value,
    sha256: &str,
    name: &str,
    repo: &str,
) -> Result<(), Refused> {
    if !text(bundle, &["mediaType"])?.starts_with("application/vnd.dev.sigstore.bundle") {
        return Err(Refused::Unreadable);
    }
    let material = bundle
        .get("verificationMaterial")
        .ok_or(Refused::Unreadable)?;
    // v0.3 bundles carry the certificate alone; older ones a chain, the leaf first.
    let leaf_b64 = text(material, &["certificate", "rawBytes"]).or_else(|_| {
        material
            .pointer("/x509CertificateChain/certificates/0/rawBytes")
            .and_then(serde_json::Value::as_str)
            .ok_or(Refused::Unreadable)
    })?;
    let leaf_der = b64(leaf_b64)?;
    let leaf = Certificate::from_der(&leaf_der).map_err(|_why| Refused::Unreadable)?;
    issued_by_fulcio(&leaf)?;
    built_by(&leaf, repo)?;

    let envelope = bundle.get("dsseEnvelope").ok_or(Refused::Unreadable)?;
    let payload_type = text(envelope, &["payloadType"])?;
    let payload = b64(text(envelope, &["payload"])?)?;
    let sig_b64 = envelope
        .pointer("/signatures/0/sig")
        .and_then(serde_json::Value::as_str)
        .ok_or(Refused::Unreadable)?;
    let sig = b64(sig_b64)?;
    let key = leaf_key(&leaf)?;
    let signature = p256::ecdsa::Signature::from_der(&sig).map_err(|_why| Refused::BadSignature)?;
    key.verify(&pae(payload_type, &payload), &signature)
        .map_err(|_why| Refused::BadSignature)?;
    names_the_file(payload_type, &payload, sha256, name)?;
    logged(material, &leaf, &leaf_der, &payload, sig_b64)
}

/// DSSE's pre-authentication encoding: what the signature is over.
fn pae(payload_type: &str, payload: &[u8]) -> Vec<u8> {
    let mut m = format!(
        "DSSEv1 {} {payload_type} {} ",
        payload_type.len(),
        payload.len()
    )
    .into_bytes();
    m.extend_from_slice(payload);
    m
}

/// The leaf certificate was signed by Fulcio's intermediate.
fn issued_by_fulcio(leaf: &Certificate) -> Result<(), Refused> {
    let ca =
        Certificate::from_der(&b64(FULCIO_INTERMEDIATE)?).map_err(|_why| Refused::NotFulcio)?;
    signed_by(leaf, &ca)
}

/// `cert` carries a P-384 ECDSA signature by `issuer`'s key.
fn signed_by(cert: &Certificate, issuer: &Certificate) -> Result<(), Refused> {
    if cert.tbs_certificate.issuer != issuer.tbs_certificate.subject
        || cert.signature_algorithm.oid.to_string() != OID_ECDSA_SHA384
    {
        return Err(Refused::NotFulcio);
    }
    let key = p384::ecdsa::VerifyingKey::from_sec1_bytes(
        issuer
            .tbs_certificate
            .subject_public_key_info
            .subject_public_key
            .raw_bytes(),
    )
    .map_err(|_why| Refused::NotFulcio)?;
    let tbs = cert
        .tbs_certificate
        .to_der()
        .map_err(|_why| Refused::NotFulcio)?;
    let raw = cert.signature.as_bytes().ok_or(Refused::NotFulcio)?;
    let signature = p384::ecdsa::Signature::from_der(raw).map_err(|_why| Refused::NotFulcio)?;
    key.verify(&tbs, &signature)
        .map_err(|_why| Refused::NotFulcio)
}

/// A Fulcio extension's text, if the certificate has it.
fn extension(cert: &Certificate, oid: &str) -> Option<String> {
    cert.tbs_certificate
        .extensions
        .as_ref()?
        .iter()
        .find(|e| e.extn_id.to_string() == oid)
        .and_then(|e| {
            x509_cert::der::asn1::Utf8StringRef::from_der(e.extn_value.as_bytes())
                .ok()
                .map(|s| s.as_str().to_owned())
        })
}

/// Issued to a GitHub-hosted run of `repo`'s release workflow.
fn built_by(leaf: &Certificate, repo: &str) -> Result<(), Refused> {
    let url = format!("https://github.com/{repo}");
    let ok = extension(leaf, OID_ISSUER).as_deref() == Some(ACTIONS_ISSUER)
        && extension(leaf, OID_SOURCE_REPO).as_deref() == Some(url.as_str())
        && extension(leaf, OID_RUNNER).as_deref() == Some("github-hosted")
        && extension(leaf, OID_BUILD_SIGNER)
            .is_some_and(|s| s.starts_with(&format!("{url}/{WORKFLOW}")));
    if ok {
        Ok(())
    } else {
        Err(Refused::OtherBuilder)
    }
}

/// The leaf's P-256 key, which signs the statement.
fn leaf_key(leaf: &Certificate) -> Result<p256::ecdsa::VerifyingKey, Refused> {
    p256::ecdsa::VerifyingKey::from_sec1_bytes(
        leaf.tbs_certificate
            .subject_public_key_info
            .subject_public_key
            .raw_bytes(),
    )
    .map_err(|_why| Refused::BadSignature)
}

/// The in-toto statement is SLSA provenance and one of its subjects is the zip, by hash
/// and by name: CI names it for the version it built.
fn names_the_file(
    payload_type: &str,
    payload: &[u8],
    sha256: &str,
    name: &str,
) -> Result<(), Refused> {
    if payload_type != "application/vnd.in-toto+json" {
        return Err(Refused::Unreadable);
    }
    let statement: serde_json::Value =
        serde_json::from_slice(payload).map_err(|_why| Refused::Unreadable)?;
    if !text(&statement, &["_type"])?.starts_with("https://in-toto.io/Statement/")
        || !text(&statement, &["predicateType"])?.starts_with("https://slsa.dev/provenance/")
    {
        return Err(Refused::Unreadable);
    }
    let named = statement
        .get("subject")
        .and_then(serde_json::Value::as_array)
        .is_some_and(|subjects| {
            subjects.iter().any(|s| {
                s.pointer("/digest/sha256")
                    .and_then(serde_json::Value::as_str)
                    .is_some_and(|d| d.eq_ignore_ascii_case(sha256))
                    && s.get("name").and_then(serde_json::Value::as_str) == Some(name)
            })
        });
    if named {
        Ok(())
    } else {
        Err(Refused::OtherFile)
    }
}

/// Rekor logged this signature while the certificate was valid: its signed entry
/// timestamp checks with Rekor's key, its time is inside the certificate's ten minutes,
/// and the entry it signs is this statement's hash, signature and certificate.
fn logged(
    material: &serde_json::Value,
    leaf: &Certificate,
    leaf_der: &[u8],
    payload: &[u8],
    sig_b64: &str,
) -> Result<(), Refused> {
    let rekor_spki = b64(REKOR_KEY)?;
    let log_id = sha2::Sha256::digest(&rekor_spki);
    let spki = x509_cert::spki::SubjectPublicKeyInfoRef::from_der(&rekor_spki)
        .map_err(|_why| Refused::NotLogged)?;
    let rekor = p256::ecdsa::VerifyingKey::from_sec1_bytes(spki.subject_public_key.raw_bytes())
        .map_err(|_why| Refused::NotLogged)?;
    let entries = material
        .get("tlogEntries")
        .and_then(serde_json::Value::as_array)
        .ok_or(Refused::NotLogged)?;
    let validity = &leaf.tbs_certificate.validity;
    let from = validity.not_before.to_unix_duration().as_secs();
    let until = validity.not_after.to_unix_duration().as_secs();
    let checks = |e: &serde_json::Value| -> Option<()> {
        let id = b64(e.pointer("/logId/keyId")?.as_str()?).ok()?;
        if id[..] != log_id[..] {
            return None;
        }
        // Numbers arrive as strings (protobuf's JSON for 64-bit integers).
        let index: u64 = e.get("logIndex")?.as_str()?.parse().ok()?;
        let time: u64 = e.get("integratedTime")?.as_str()?.parse().ok()?;
        let body = e.get("canonicalizedBody")?.as_str()?;
        let set = b64(e
            .pointer("/inclusionPromise/signedEntryTimestamp")?
            .as_str()?)
        .ok()?;
        // What Rekor signed: its canonical JSON (keys sorted, no spaces).
        let signed = format!(
            r#"{{"body":"{body}","integratedTime":{time},"logID":"{}","logIndex":{index}}}"#,
            hex(&log_id)
        );
        let signature = p256::ecdsa::Signature::from_der(&set).ok()?;
        rekor.verify(signed.as_bytes(), &signature).ok()?;
        (from..=until).contains(&time).then_some(())?;
        entry_is(&b64(body).ok()?, leaf_der, payload, sig_b64)
    };
    entries.iter().find_map(checks).ok_or(Refused::NotLogged)
}

/// A Rekor `dsse` entry records this payload's hash, this signature and this certificate.
fn entry_is(body: &[u8], leaf_der: &[u8], payload: &[u8], sig_b64: &str) -> Option<()> {
    let entry: serde_json::Value = serde_json::from_slice(body).ok()?;
    if entry.get("kind")?.as_str()? != "dsse" {
        return None;
    }
    let spec = entry.get("spec")?;
    let payload_hash = spec.pointer("/payloadHash/value")?.as_str()?;
    if payload_hash != hex(&sha2::Sha256::digest(payload)) {
        return None;
    }
    spec.get("signatures")?.as_array()?.iter().find_map(|s| {
        if s.get("signature")?.as_str()? != sig_b64 {
            return None;
        }
        // The verifier: the certificate as PEM, in base64.
        let pem = String::from_utf8(b64(s.get("verifier")?.as_str()?).ok()?).ok()?;
        let der: String = pem
            .lines()
            .filter(|l| !l.starts_with("-----"))
            .collect::<Vec<_>>()
            .concat();
        (b64(&der).ok()? == leaf_der).then_some(())
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// GitHub's answer for v0.4.7-beta's zip (its signed URL removed).
    const REAL: &str = include_str!("../../tests/update/attestation-v0.4.7-beta.json");
    const ZIP: &str = "56f6b16158bd82185da77e66ac462af6c14884443dbdce324bd95894179827f5";
    const NAME: &str = "seraphim-v0.4.7-beta-windows-x64.zip";
    const REPO: &str = "Arty2/seraphim";

    #[test]
    fn the_built_in_intermediate_is_fulcios() {
        let root = Certificate::from_der(&b64(FULCIO_ROOT).unwrap()).unwrap();
        let ca = Certificate::from_der(&b64(FULCIO_INTERMEDIATE).unwrap()).unwrap();
        assert_eq!(signed_by(&ca, &root), Ok(()));
        assert_eq!(signed_by(&root, &root), Ok(()), "the root signs itself");
    }

    #[test]
    fn a_real_release_attestation_checks() {
        assert_eq!(verify(REAL, ZIP, NAME, REPO), Ok(()));
        assert_eq!(verify(REAL, &ZIP.to_uppercase(), NAME, REPO), Ok(()));
    }

    #[test]
    fn another_file_or_repository_is_refused() {
        let other = ZIP.replace('5', "6");
        assert_eq!(verify(REAL, &other, NAME, REPO), Err(Refused::OtherFile));
        assert_eq!(
            verify(REAL, ZIP, NAME, "someone/seraphim"),
            Err(Refused::OtherBuilder)
        );
    }

    #[test]
    fn an_older_release_listed_as_a_newer_one_is_refused() {
        // Attested and unchanged, but another version than the release says.
        for name in ["seraphim-v9.9.9-windows-x64.zip", "seraphim.exe", ""] {
            assert_eq!(verify(REAL, ZIP, name, REPO), Err(Refused::OtherFile));
        }
    }

    #[test]
    fn nothing_listed_is_refused() {
        assert_eq!(
            verify(r#"{"attestations":[]}"#, ZIP, NAME, REPO),
            Err(Refused::Missing)
        );
        assert_eq!(verify("not json", ZIP, NAME, REPO), Err(Refused::Missing));
        assert_eq!(
            verify(r#"{"attestations":[{"bundle":{}}]}"#, ZIP, NAME, REPO),
            Err(Refused::Unreadable)
        );
    }

    fn edited(f: impl FnOnce(&mut serde_json::Value)) -> String {
        let mut v: serde_json::Value = serde_json::from_str(REAL).unwrap();
        f(v.pointer_mut("/attestations/0/bundle").unwrap());
        v.to_string()
    }

    #[test]
    fn a_changed_statement_is_refused() {
        // Another statement under the same signature: what a forger would try.
        let json = edited(|b| {
            let payload = b.pointer_mut("/dsseEnvelope/payload").unwrap();
            let mut statement = b64(payload.as_str().unwrap()).unwrap();
            let at = statement.len() / 2;
            statement[at] ^= 1;
            *payload = B64.encode(statement).into();
        });
        assert_eq!(verify(&json, ZIP, NAME, REPO), Err(Refused::BadSignature));
    }

    #[test]
    fn a_changed_signature_or_certificate_is_refused() {
        let json = edited(|b| {
            let sig = b.pointer_mut("/dsseEnvelope/signatures/0/sig").unwrap();
            let mut raw = b64(sig.as_str().unwrap()).unwrap();
            let last = raw.len() - 1;
            raw[last] ^= 1;
            *sig = B64.encode(raw).into();
        });
        assert_eq!(verify(&json, ZIP, NAME, REPO), Err(Refused::BadSignature));
        // The root's own certificate in the leaf's place: not one the intermediate issued.
        let json = edited(|b| {
            *b.pointer_mut("/verificationMaterial/certificate/rawBytes")
                .unwrap() = FULCIO_ROOT.into();
        });
        assert_eq!(verify(&json, ZIP, NAME, REPO), Err(Refused::NotFulcio));
    }

    #[test]
    fn an_unlogged_or_mistimed_signature_is_refused() {
        let json = edited(|b| {
            *b.pointer_mut("/verificationMaterial/tlogEntries").unwrap() = serde_json::json!([]);
        });
        assert_eq!(verify(&json, ZIP, NAME, REPO), Err(Refused::NotLogged));
        // A later time breaks the log's signature over it.
        let json = edited(|b| {
            let t = b
                .pointer_mut("/verificationMaterial/tlogEntries/0/integratedTime")
                .unwrap();
            let later = t.as_str().unwrap().parse::<u64>().unwrap() + 3600;
            *t = later.to_string().into();
        });
        assert_eq!(verify(&json, ZIP, NAME, REPO), Err(Refused::NotLogged));
    }
}
