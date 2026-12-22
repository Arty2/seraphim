//! TLS for the remote's server, by Windows' own Schannel, with a certificate Seraphim
//! makes for itself and keeps in the user's certificate store
//! (docs/proposals/remote-control.md).
//!
//! TLS 1.2 only: what every browser since 2014 speaks, with none of 1.3's messages after
//! the handshake to answer.

use std::ffi::c_void;
use std::io::{self, Read, Write};
use std::net::{Ipv4Addr, TcpStream};
use std::sync::Arc;
use std::time::{Duration, Instant};

use windows::Win32::Foundation::{
    FILETIME, SEC_E_INCOMPLETE_MESSAGE, SEC_E_OK, SEC_I_CONTEXT_EXPIRED, SEC_I_CONTINUE_NEEDED,
};
use windows::Win32::Security::Authentication::Identity as sspi;
use windows::Win32::Security::Credentials::SecHandle;
use windows::Win32::Security::Cryptography as crypt;
use windows::core::{HSTRING, PCWSTR, PWSTR};

/// How long a certificate lasts. Safari takes none over 825 days.
const VALID_DAYS: u64 = 800;
/// A certificate with less than this left is replaced when the server starts.
const RENEW_DAYS: u64 = 30;
/// 100 ns intervals in a day, as FILETIME counts.
const DAY: u64 = 24 * 3600 * 10_000_000;
/// The most a handshake may gather before a whole message: more is no TLS client.
const MAX_HANDSHAKE: usize = 64 * 1024;
/// The longest a whole handshake may take: the socket's own limit is for one read, so a
/// byte now and then would hold the connection for days.
const HANDSHAKE_WAIT: Duration = Duration::from_secs(30);
/// wincrypt.h's CERT_ALT_NAME_DNS_NAME and CERT_ALT_NAME_IP_ADDRESS, not in the crate.
const ALT_NAME_DNS: u32 = 3;
const ALT_NAME_IP: u32 = 8;
/// What one read asks the socket for.
const CHUNK: usize = 16 * 1024;

fn failed(what: &str, e: &windows::core::Error) -> io::Error {
    io::Error::other(format!("{what}: {:08x} {}", e.code().0, e.message()))
}

/// Fills `out` with bytes nobody can guess.
///
/// # Errors
///
/// When Windows has none to give; `out` mustn't be used then.
pub fn random(out: &mut [u8]) -> io::Result<()> {
    // SAFETY: the slice is valid for the call, which writes exactly its length.
    unsafe { crypt::BCryptGenRandom(None, out, crypt::BCRYPT_USE_SYSTEM_PREFERRED_RNG) }
        .ok()
        .map_err(|e| failed("random", &e))
}

/// A certificate this process holds.
struct Certificate(*mut crypt::CERT_CONTEXT);

// SAFETY: a CERT_CONTEXT is counted, never changed after it's made, and Windows lets any
// thread use and free it.
unsafe impl Send for Certificate {}
// SAFETY: as above: shared use only reads it.
unsafe impl Sync for Certificate {}

impl Drop for Certificate {
    fn drop(&mut self) {
        // SAFETY: this is the one count this value owns.
        let _ = unsafe { crypt::CertFreeCertificateContext(Some(self.0)) };
    }
}

impl Certificate {
    /// The certificate's bytes, as sent to every device.
    fn der(&self) -> &[u8] {
        // SAFETY: the context is alive as long as `self`, and says how long its bytes are.
        unsafe {
            let c = &*self.0;
            std::slice::from_raw_parts(c.pbCertEncoded, c.cbCertEncoded as usize)
        }
    }

    /// Days left before it runs out.
    fn days_left(&self) -> u64 {
        // SAFETY: a valid context always has its info.
        let end = unsafe { (*(*self.0).pCertInfo).NotAfter };
        ticks(end).saturating_sub(now_ticks()) / DAY
    }

    /// Its SHA-256 fingerprint in hexadecimal pairs, as browsers show it.
    fn fingerprint(&self) -> String {
        let mut hash = [0u8; 32];
        // SAFETY: both slices are valid for the call.
        let done = unsafe {
            crypt::BCryptHash(crypt::BCRYPT_SHA256_ALG_HANDLE, None, self.der(), &mut hash)
        };
        if done.is_err() {
            return String::new();
        }
        hash.map(|b| format!("{b:02X}")).join(":")
    }
}

fn ticks(t: FILETIME) -> u64 {
    (u64::from(t.dwHighDateTime) << 32) | u64::from(t.dwLowDateTime)
}

fn now_ticks() -> u64 {
    // SAFETY: plain query.
    ticks(unsafe { windows::Win32::System::SystemInformation::GetSystemTimeAsFileTime() })
}

fn system_time(ticks: u64) -> io::Result<windows::Win32::Foundation::SYSTEMTIME> {
    let t = FILETIME {
        dwLowDateTime: (ticks & 0xffff_ffff) as u32,
        dwHighDateTime: (ticks >> 32) as u32,
    };
    let mut out = windows::Win32::Foundation::SYSTEMTIME::default();
    // SAFETY: both pointers are valid for the call.
    unsafe { windows::Win32::System::Time::FileTimeToSystemTime(&t, &mut out) }
        .map_err(|e| failed("certificate dates", &e))?;
    Ok(out)
}

/// The user's own certificate store.
struct Store(crypt::HCERTSTORE);

impl Store {
    fn open() -> io::Result<Self> {
        // SAFETY: a constant name; the handle is closed in Drop.
        unsafe { crypt::CertOpenSystemStoreW(None, windows::core::w!("MY")) }
            .map(Self)
            .map_err(|e| failed("the certificate store", &e))
    }

    /// The certificates whose subject holds `subject`.
    fn find(&self, subject: &str) -> Vec<Certificate> {
        let subject = HSTRING::from(subject);
        let mut found = Vec::new();
        let mut last: *const crypt::CERT_CONTEXT = std::ptr::null();
        loop {
            // SAFETY: the store is open and the text outlives the call, which frees `last`
            // (the previous one, whose own count each `Certificate` below duplicated).
            let next = unsafe {
                crypt::CertFindCertificateInStore(
                    self.0,
                    crypt::X509_ASN_ENCODING,
                    0,
                    crypt::CERT_FIND_SUBJECT_STR_W,
                    Some(subject.as_ptr().cast()),
                    (!last.is_null()).then_some(last),
                )
            };
            if next.is_null() {
                return found;
            }
            // SAFETY: a valid context; the duplicate is this value's own.
            found.push(Certificate(unsafe {
                crypt::CertDuplicateCertificateContext(Some(next))
            }));
            last = next;
        }
    }

    fn add(&self, c: &Certificate) -> io::Result<()> {
        // SAFETY: both are alive for the call.
        unsafe {
            crypt::CertAddCertificateContextToStore(
                Some(self.0),
                c.0,
                crypt::CERT_STORE_ADD_REPLACE_EXISTING,
                None,
            )
        }
        .map_err(|e| failed("keeping the certificate", &e))
    }
}

impl Drop for Store {
    fn drop(&mut self) {
        // SAFETY: opened in `open`, closed once.
        let _ = unsafe { crypt::CertCloseStore(Some(self.0), 0) };
    }
}

/// A key or provider handle of Windows' key storage.
struct Key(crypt::NCRYPT_HANDLE);

impl Drop for Key {
    fn drop(&mut self) {
        // SAFETY: made by NCrypt, freed once.
        let _ = unsafe { crypt::NCryptFreeObject(self.0) };
    }
}

/// Encodes a certificate structure.
///
/// # Safety
///
/// `value` points to what `kind` says it is.
unsafe fn encode(kind: windows::core::PCSTR, value: *const c_void) -> io::Result<Vec<u8>> {
    let mut size = 0u32;
    let encoded = |out: Option<*mut c_void>, size: &mut u32| {
        // SAFETY: the caller vouches for `value`; `out` has the size the first call gave.
        unsafe {
            crypt::CryptEncodeObjectEx(
                crypt::X509_ASN_ENCODING,
                kind,
                value,
                crypt::CRYPT_ENCODE_OBJECT_FLAGS(0),
                None,
                out,
                size,
            )
        }
        .map_err(|e| failed("encoding the certificate", &e))
    };
    encoded(None, &mut size)?;
    let mut out = vec![0u8; size as usize];
    encoded(Some(out.as_mut_ptr().cast()), &mut size)?;
    out.truncate(size as usize);
    Ok(out)
}

/// The names and addresses the certificate is for, as its extension holds them.
fn alternative_names(names: &[String], addresses: &[Ipv4Addr]) -> io::Result<Vec<u8>> {
    let names: Vec<HSTRING> = names.iter().map(HSTRING::from).collect();
    let mut octets: Vec<[u8; 4]> = addresses.iter().map(Ipv4Addr::octets).collect();
    let mut entries: Vec<crypt::CERT_ALT_NAME_ENTRY> = names
        .iter()
        .map(|n| crypt::CERT_ALT_NAME_ENTRY {
            dwAltNameChoice: ALT_NAME_DNS,
            Anonymous: crypt::CERT_ALT_NAME_ENTRY_0 {
                pwszDNSName: PWSTR(n.as_ptr().cast_mut()),
            },
        })
        .collect();
    entries.extend(octets.iter_mut().map(|o| crypt::CERT_ALT_NAME_ENTRY {
        dwAltNameChoice: ALT_NAME_IP,
        Anonymous: crypt::CERT_ALT_NAME_ENTRY_0 {
            IPAddress: crypt::CRYPT_INTEGER_BLOB {
                cbData: 4,
                pbData: o.as_mut_ptr(),
            },
        },
    }));
    let info = crypt::CERT_ALT_NAME_INFO {
        cAltEntry: entries.len() as u32,
        rgAltEntry: entries.as_mut_ptr(),
    };
    // SAFETY: a CERT_ALT_NAME_INFO, as the kind says; what it points to outlives the call.
    unsafe { encode(crypt::X509_ALTERNATE_NAME, (&raw const info).cast()) }
}

/// Makes a certificate: its key stays in Windows' key storage for this user, under
/// `subject`, and can't be taken out of it.
fn make(subject: &str, names: &[String], addresses: &[Ipv4Addr]) -> io::Result<Certificate> {
    let key_name = HSTRING::from(subject);
    let mut provider = crypt::NCRYPT_PROV_HANDLE::default();
    // SAFETY: a constant name and a valid out-pointer.
    unsafe { crypt::NCryptOpenStorageProvider(&mut provider, crypt::MS_KEY_STORAGE_PROVIDER, 0) }
        .map_err(|e| failed("key storage", &e))?;
    let _provider = Key(crypt::NCRYPT_HANDLE(provider.0));
    let mut key = crypt::NCRYPT_KEY_HANDLE::default();
    // SAFETY: the provider is open; the texts outlive the call.
    unsafe {
        crypt::NCryptCreatePersistedKey(
            provider,
            &mut key,
            crypt::BCRYPT_ECDSA_P256_ALGORITHM,
            &key_name,
            crypt::CERT_KEY_SPEC(0),
            crypt::NCRYPT_OVERWRITE_KEY_FLAG,
        )
    }
    .map_err(|e| failed("making a key", &e))?;
    let _key = Key(crypt::NCRYPT_HANDLE(key.0));
    // SAFETY: just made, not finalized yet.
    unsafe { crypt::NCryptFinalizeKey(key, crypt::NCRYPT_FLAGS(0)) }
        .map_err(|e| failed("keeping the key", &e))?;

    let x500 = HSTRING::from(format!("CN={subject}"));
    let mut size = 0u32;
    let named = |out: Option<*mut u8>, size: &mut u32| {
        // SAFETY: the text outlives the call; `out` has the size the first call gave.
        unsafe {
            crypt::CertStrToNameW(
                crypt::X509_ASN_ENCODING,
                &x500,
                crypt::CERT_X500_NAME_STR,
                None,
                out,
                size,
                None,
            )
        }
        .map_err(|e| failed("the certificate's name", &e))
    };
    named(None, &mut size)?;
    let mut name = vec![0u8; size as usize];
    named(Some(name.as_mut_ptr()), &mut size)?;
    let name = crypt::CRYPT_INTEGER_BLOB {
        cbData: size,
        pbData: name.as_mut_ptr(),
    };

    let mut san = alternative_names(names, addresses)?;
    let mut server = [windows::core::PSTR(
        crypt::szOID_PKIX_KP_SERVER_AUTH.0.cast_mut(),
    )];
    let usage = crypt::CTL_USAGE {
        cUsageIdentifier: 1,
        rgpszUsageIdentifier: server.as_mut_ptr(),
    };
    // SAFETY: a CTL_USAGE, as the kind says; what it points to outlives the call.
    let mut usage = unsafe { encode(crypt::X509_ENHANCED_KEY_USAGE, (&raw const usage).cast()) }?;
    let extension = |id: windows::core::PCSTR, value: &mut Vec<u8>| crypt::CERT_EXTENSION {
        pszObjId: windows::core::PSTR(id.0.cast_mut()),
        fCritical: false.into(),
        Value: crypt::CRYPT_INTEGER_BLOB {
            cbData: value.len() as u32,
            pbData: value.as_mut_ptr(),
        },
    };
    let mut extensions = [
        extension(crypt::szOID_SUBJECT_ALT_NAME2, &mut san),
        extension(crypt::szOID_ENHANCED_KEY_USAGE, &mut usage),
    ];
    let extensions = crypt::CERT_EXTENSIONS {
        cExtension: extensions.len() as u32,
        rgExtension: extensions.as_mut_ptr(),
    };
    let algorithm = crypt::CRYPT_ALGORITHM_IDENTIFIER {
        pszObjId: windows::core::PSTR(crypt::szOID_ECDSA_SHA256.0.cast_mut()),
        ..Default::default()
    };
    // Where Schannel finds the key: it opens it itself.
    let provider_info = crypt::CRYPT_KEY_PROV_INFO {
        pwszContainerName: PWSTR(key_name.as_ptr().cast_mut()),
        pwszProvName: PWSTR(crypt::MS_KEY_STORAGE_PROVIDER.0.cast_mut()),
        ..Default::default()
    };
    // From yesterday, for a device whose clock is behind.
    let start = system_time(now_ticks() - DAY)?;
    let end = system_time(now_ticks() + VALID_DAYS * DAY)?;
    // SAFETY: every pointer is to a local that outlives the call, and none is written.
    let made = unsafe {
        crypt::CertCreateSelfSignCertificate(
            Some(crypt::HCRYPTPROV_OR_NCRYPT_KEY_HANDLE(key.0)),
            &name,
            crypt::CERT_CREATE_SELFSIGN_FLAGS(0),
            Some(&provider_info),
            Some(&algorithm),
            Some(&start),
            Some(&end),
            Some(&extensions),
        )
    };
    if made.is_null() {
        return Err(failed(
            "making the certificate",
            &windows::core::Error::from_thread(),
        ));
    }
    Ok(Certificate(made))
}

/// The credentials Schannel answers with: the certificate, TLS 1.2 only.
struct Credentials {
    handle: SecHandle,
    certificate: Certificate,
}

// SAFETY: Schannel's credential handles may be used by several threads at once; this one
// is only freed when the last user is gone (Arc).
unsafe impl Send for Credentials {}
// SAFETY: as above.
unsafe impl Sync for Credentials {}

impl Credentials {
    fn new(certificate: Certificate) -> io::Result<Self> {
        let mut certificates = [certificate.0];
        let mut parameters = [sspi::TLS_PARAMETERS {
            grbitDisabledProtocols: !sspi::SP_PROT_TLS1_2_SERVER,
            ..Default::default()
        }];
        let wanted = sspi::SCH_CREDENTIALS {
            dwVersion: sspi::SCH_CREDENTIALS_VERSION,
            cCreds: 1,
            paCred: certificates.as_mut_ptr(),
            dwFlags: sspi::SCH_USE_STRONG_CRYPTO.0,
            cTlsParameters: 1,
            pTlsParameters: parameters.as_mut_ptr(),
            ..Default::default()
        };
        let mut handle = SecHandle::default();
        // SAFETY: `wanted` is what this package takes, and all it points to outlives the
        // call; Schannel keeps its own count of the certificate.
        unsafe {
            sspi::AcquireCredentialsHandleW(
                PCWSTR::null(),
                sspi::UNISP_NAME_W,
                sspi::SECPKG_CRED_INBOUND,
                None,
                Some((&raw const wanted).cast()),
                None,
                None,
                &mut handle,
                None,
            )
        }
        .map_err(|e| failed("Schannel", &e))?;
        Ok(Self {
            handle,
            certificate,
        })
    }
}

impl Drop for Credentials {
    fn drop(&mut self) {
        // SAFETY: acquired in `new`, freed once.
        let _ = unsafe { sspi::FreeCredentialsHandle(&self.handle) };
    }
}

/// The server's side of TLS: makes connections private.
pub struct Acceptor(Arc<Credentials>);

impl std::fmt::Debug for Acceptor {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Acceptor").finish_non_exhaustive()
    }
}

impl Acceptor {
    /// With the certificate kept under `subject`, made (for these names and addresses)
    /// when there's none or it runs out soon. A device keeps trusting it while it stays
    /// the same, so another address doesn't make another one.
    ///
    /// # Errors
    ///
    /// When Windows can't make or keep one.
    pub fn new(subject: &str, names: &[String], addresses: &[Ipv4Addr]) -> io::Result<Self> {
        let store = Store::open()?;
        let mut old = store.find(subject);
        old.sort_by_key(|c| std::cmp::Reverse(c.days_left()));
        if let Some(c) = old
            .into_iter()
            .next()
            .filter(|c| c.days_left() > RENEW_DAYS)
        {
            match Credentials::new(c) {
                Ok(c) => return Ok(Self(Arc::new(c))),
                // Its key is gone (a copied profile): another one is made below.
                Err(e) => tracing::warn!(error = %e, "remote: the certificate can't be used"),
            }
        }
        forget(&store, subject);
        let made = make(subject, names, addresses)?;
        store.add(&made)?;
        tracing::info!("remote: made a certificate");
        Ok(Self(Arc::new(Credentials::new(made)?)))
    }

    /// The certificate's SHA-256 fingerprint, as a browser's details show it.
    pub fn fingerprint(&self) -> String {
        self.0.certificate.fingerprint()
    }

    /// Does the handshake.
    ///
    /// # Errors
    ///
    /// When the device doesn't finish it (it refuses the certificate, or goes).
    pub fn accept(&self, socket: TcpStream) -> io::Result<Stream> {
        let mut s = Stream {
            socket,
            context: Context {
                handle: None,
                credentials: Arc::clone(&self.0),
            },
            sizes: sspi::SecPkgContext_StreamSizes::default(),
            coded: Vec::new(),
            clear: Vec::new(),
            taken: 0,
            ended: false,
        };
        s.handshake()?;
        Ok(s)
    }
}

fn forget(store: &Store, subject: &str) {
    for c in store.find(subject) {
        // SAFETY: the call frees one count even when it fails: a duplicate's.
        let _ = unsafe {
            crypt::CertDeleteCertificateFromStore(crypt::CertDuplicateCertificateContext(Some(c.0)))
        };
    }
}

/// Takes the certificate kept under `subject`, and its key, away.
///
/// # Errors
///
/// When the store or the key can't be opened.
pub fn remove(subject: &str) -> io::Result<()> {
    forget(&Store::open()?, subject);
    let mut provider = crypt::NCRYPT_PROV_HANDLE::default();
    // SAFETY: a constant name and a valid out-pointer.
    unsafe { crypt::NCryptOpenStorageProvider(&mut provider, crypt::MS_KEY_STORAGE_PROVIDER, 0) }
        .map_err(|e| failed("key storage", &e))?;
    let _provider = Key(crypt::NCRYPT_HANDLE(provider.0));
    let mut key = crypt::NCRYPT_KEY_HANDLE::default();
    // SAFETY: the provider is open and the name outlives the call; deleting frees the key.
    unsafe {
        crypt::NCryptOpenKey(
            provider,
            &mut key,
            &HSTRING::from(subject),
            crypt::CERT_KEY_SPEC(0),
            crypt::NCRYPT_FLAGS(0),
        )
        .and_then(|()| crypt::NCryptDeleteKey(key, 0))
    }
    .map_err(|e| failed("the certificate's key", &e))
}

/// One connection's TLS state.
struct Context {
    handle: Option<SecHandle>,
    /// Kept as long as the context, which was made from it.
    credentials: Arc<Credentials>,
}

impl Drop for Context {
    fn drop(&mut self) {
        if let Some(h) = &self.handle {
            // SAFETY: made by AcceptSecurityContext, deleted once.
            let _ = unsafe { sspi::DeleteSecurityContext(h) };
        }
    }
}

fn buffer(kind: u32, bytes: &mut [u8]) -> sspi::SecBuffer {
    sspi::SecBuffer {
        cbBuffer: bytes.len() as u32,
        BufferType: kind,
        pvBuffer: bytes.as_mut_ptr().cast(),
    }
}

fn describe(buffers: &mut [sspi::SecBuffer]) -> sspi::SecBufferDesc {
    sspi::SecBufferDesc {
        ulVersion: sspi::SECBUFFER_VERSION,
        cBuffers: buffers.len() as u32,
        pBuffers: buffers.as_mut_ptr(),
    }
}

/// A private connection, for one thread at a time.
pub struct Stream {
    socket: TcpStream,
    context: Context,
    sizes: sspi::SecPkgContext_StreamSizes,
    /// Come from the socket, not decrypted yet.
    coded: Vec<u8>,
    /// Decrypted; `taken` of it read already.
    clear: Vec<u8>,
    taken: usize,
    /// The device said it's done.
    ended: bool,
}

// SAFETY: a security context may move between threads; `&mut self` keeps it to one at a
// time.
unsafe impl Send for Stream {}

impl std::fmt::Debug for Stream {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Stream").finish_non_exhaustive()
    }
}

impl Stream {
    /// More from the socket; whether there was any.
    fn receive(&mut self) -> io::Result<bool> {
        let had = self.coded.len();
        self.coded.resize(had + CHUNK, 0);
        let got = self.socket.read(&mut self.coded[had..]);
        self.coded.truncate(had + *got.as_ref().unwrap_or(&0));
        got.map(|n| n > 0)
    }

    fn handshake(&mut self) -> io::Result<()> {
        let until = Instant::now() + HANDSHAKE_WAIT;
        loop {
            if Instant::now() >= until {
                return Err(io::ErrorKind::TimedOut.into());
            }
            if !self.receive()? {
                return Err(io::ErrorKind::UnexpectedEof.into());
            }
            loop {
                let state = self.handshake_step()?;
                if state == SEC_E_OK {
                    let handle = self.context.handle.as_ref().ok_or(io::ErrorKind::Other)?;
                    // SAFETY: the context is made, and this attribute fills this struct.
                    unsafe {
                        sspi::QueryContextAttributesW(
                            handle,
                            sspi::SECPKG_ATTR_STREAM_SIZES,
                            (&raw mut self.sizes).cast(),
                        )
                    }
                    .map_err(|e| failed("TLS sizes", &e))?;
                    return Ok(());
                }
                if state == SEC_E_INCOMPLETE_MESSAGE || self.coded.is_empty() {
                    break;
                }
            }
            if self.coded.len() > MAX_HANDSHAKE {
                return Err(io::ErrorKind::InvalidData.into());
            }
        }
    }

    /// Hands Schannel what came and sends what it answers. Done, more to come, or the
    /// message isn't whole yet.
    fn handshake_step(&mut self) -> io::Result<windows::core::HRESULT> {
        let mut input = [
            buffer(sspi::SECBUFFER_TOKEN, &mut self.coded),
            sspi::SecBuffer::default(),
        ];
        let input = describe(&mut input);
        let mut output = [sspi::SecBuffer {
            BufferType: sspi::SECBUFFER_TOKEN,
            ..Default::default()
        }];
        let mut answer = describe(&mut output);
        let mut attributes = 0u32;
        let mut made = SecHandle::default();
        let old = self.context.handle;
        // SAFETY: every pointer is to a local or to `self.coded`, which outlive the call;
        // the first call has no context and gets a new one, later ones update theirs.
        let state = unsafe {
            sspi::AcceptSecurityContext(
                Some(&self.context.credentials.handle),
                old.as_ref().map(std::ptr::from_ref),
                Some(&input),
                sspi::ASC_REQ_STREAM
                    | sspi::ASC_REQ_CONFIDENTIALITY
                    | sspi::ASC_REQ_REPLAY_DETECT
                    | sspi::ASC_REQ_SEQUENCE_DETECT
                    | sspi::ASC_REQ_EXTENDED_ERROR
                    | sspi::ASC_REQ_ALLOCATE_MEMORY,
                sspi::SECURITY_NATIVE_DREP,
                Some(&mut made),
                Some(&mut answer),
                &mut attributes,
                None,
            )
        };
        if state == SEC_E_INCOMPLETE_MESSAGE {
            return Ok(state);
        }
        if old.is_none() && state.is_ok() {
            self.context.handle = Some(made);
        }
        let token = &output[0];
        if !token.pvBuffer.is_null() {
            // SAFETY: Schannel allocated these bytes for us (ASC_REQ_ALLOCATE_MEMORY); they're
            // copied, then freed once.
            let bytes = unsafe {
                let b = std::slice::from_raw_parts(
                    token.pvBuffer.cast::<u8>(),
                    token.cbBuffer as usize,
                )
                .to_vec();
                let _ = sspi::FreeContextBuffer(token.pvBuffer);
                b
            };
            // An alert too: it tells the device why it's refused.
            self.socket.write_all(&bytes)?;
        }
        if state != SEC_E_OK && state != SEC_I_CONTINUE_NEEDED {
            return Err(failed("TLS handshake", &state.into()));
        }
        // SAFETY: `input` still describes the two buffers above.
        let extra = unsafe { &*input.pBuffers.add(1) };
        let left = if extra.BufferType == sspi::SECBUFFER_EXTRA {
            extra.cbBuffer as usize
        } else {
            0
        };
        self.coded.drain(..self.coded.len() - left);
        Ok(state)
    }

    /// Decrypts one message out of what came; whether there was a whole one.
    fn decrypt(&mut self) -> io::Result<bool> {
        if self.coded.is_empty() {
            return Ok(false);
        }
        let handle = self.context.handle.as_ref().ok_or(io::ErrorKind::Other)?;
        let start = self.coded.as_ptr() as usize;
        let mut buffers = [
            buffer(sspi::SECBUFFER_DATA, &mut self.coded),
            sspi::SecBuffer::default(),
            sspi::SecBuffer::default(),
            sspi::SecBuffer::default(),
        ];
        let message = describe(&mut buffers);
        // SAFETY: decrypts inside `self.coded`, which nothing else touches meanwhile.
        let state = unsafe { sspi::DecryptMessage(handle, &message, 0, None) };
        if state == SEC_E_INCOMPLETE_MESSAGE {
            return Ok(false);
        }
        if state == SEC_I_CONTEXT_EXPIRED {
            self.ended = true;
            return Ok(true);
        }
        // Renegotiating is refused with the rest: no browser asks for it.
        if state != SEC_E_OK {
            return Err(failed("TLS", &state.into()));
        }
        let mut left = 0;
        for b in &buffers {
            if b.BufferType == sspi::SECBUFFER_DATA && b.cbBuffer > 0 {
                let at = (b.pvBuffer as usize).saturating_sub(start);
                let part = self.coded.get(at..at + b.cbBuffer as usize);
                self.clear
                    .extend_from_slice(part.ok_or(io::ErrorKind::InvalidData)?);
            } else if b.BufferType == sspi::SECBUFFER_EXTRA {
                left = b.cbBuffer as usize;
            }
        }
        self.coded.drain(..self.coded.len().saturating_sub(left));
        Ok(true)
    }
}

impl Read for Stream {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        while self.taken == self.clear.len() {
            self.clear.clear();
            self.taken = 0;
            if self.ended || buf.is_empty() {
                return Ok(0);
            }
            // The socket ending without TLS' own goodbye reads as the end: every request
            // says how long it is, so none can be taken for whole when it isn't.
            if !self.decrypt()? && !self.receive()? {
                return Ok(0);
            }
        }
        let n = buf.len().min(self.clear.len() - self.taken);
        buf[..n].copy_from_slice(&self.clear[self.taken..self.taken + n]);
        self.taken += n;
        Ok(n)
    }
}

impl Write for Stream {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        let part = &buf[..buf.len().min(self.sizes.cbMaximumMessage as usize)];
        if part.is_empty() {
            return Ok(0);
        }
        let handle = self.context.handle.as_ref().ok_or(io::ErrorKind::Other)?;
        let head = self.sizes.cbHeader as usize;
        let mut message = vec![0u8; head + part.len() + self.sizes.cbTrailer as usize];
        message[head..head + part.len()].copy_from_slice(part);
        let sent = {
            let (header, rest) = message.split_at_mut(head);
            let (data, trailer) = rest.split_at_mut(part.len());
            let mut buffers = [
                buffer(sspi::SECBUFFER_STREAM_HEADER, header),
                buffer(sspi::SECBUFFER_DATA, data),
                buffer(sspi::SECBUFFER_STREAM_TRAILER, trailer),
                sspi::SecBuffer::default(),
            ];
            let whole = describe(&mut buffers);
            // SAFETY: encrypts inside `message`, laid out as the context's sizes ask.
            unsafe { sspi::EncryptMessage(handle, 0, &whole, 0) }
                .ok()
                .map_err(|e| failed("TLS", &e))?;
            buffers[..3]
                .iter()
                .map(|b| b.cbBuffer as usize)
                .sum::<usize>()
        };
        self.socket.write_all(&message[..sent])?;
        Ok(part.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        self.socket.flush()
    }
}

/// The PC's own addresses on the networks it's on, the one it reaches others through
/// first.
pub fn local_addresses() -> Vec<Ipv4Addr> {
    use windows::Win32::NetworkManagement::{IpHelper as ip, Ndis as ndis};
    use windows::Win32::Networking::WinSock::{AF_INET, SOCKADDR_IN};
    /// What Microsoft says to start with: most PCs fit in it.
    const FIRST: u32 = 15 * 1024;
    let mut size = FIRST;
    let mut room: Vec<u64> = Vec::new();
    // The list can grow between two calls: a few tries.
    for _ in 0..3 {
        // In u64s, for the alignment of what's written there.
        room = vec![0; (size as usize).div_ceil(8)];
        // SAFETY: `room` holds `size` bytes, aligned.
        let done = unsafe {
            ip::GetAdaptersAddresses(
                u32::from(AF_INET.0),
                ip::GAA_FLAG_INCLUDE_GATEWAYS
                    | ip::GAA_FLAG_SKIP_ANYCAST
                    | ip::GAA_FLAG_SKIP_MULTICAST
                    | ip::GAA_FLAG_SKIP_DNS_SERVER,
                None,
                Some(room.as_mut_ptr().cast()),
                &mut size,
            )
        };
        match windows::Win32::Foundation::WIN32_ERROR(done) {
            windows::Win32::Foundation::NO_ERROR => break,
            windows::Win32::Foundation::ERROR_BUFFER_OVERFLOW => room.clear(),
            _ => return Vec::new(),
        }
    }
    if room.is_empty() {
        return Vec::new();
    }
    let mut found: Vec<(bool, u32, Ipv4Addr)> = Vec::new();
    let mut next = room.as_ptr().cast::<ip::IP_ADAPTER_ADDRESSES_LH>();
    // SAFETY: a list Windows wrote into `room`, which lives until the end of the function;
    // each pointer in it is null or into it.
    unsafe {
        while let Some(a) = next.as_ref() {
            next = a.Next;
            if a.OperStatus != ndis::IfOperStatusUp {
                continue;
            }
            let mut address = a.FirstUnicastAddress.cast_const();
            while let Some(u) = address.as_ref() {
                address = u.Next;
                let Some(s) = u.Address.lpSockaddr.as_ref() else {
                    continue;
                };
                if s.sa_family == AF_INET {
                    let s = &*u.Address.lpSockaddr.cast::<SOCKADDR_IN>();
                    let at = Ipv4Addr::from(u32::from_be(s.sin_addr.S_un.S_addr));
                    found.push((a.FirstGatewayAddress.is_null(), a.Ipv4Metric, at));
                }
            }
        }
    }
    found.retain(|(_, _, a)| !a.is_loopback() && !a.is_link_local() && !a.is_unspecified());
    found.sort();
    found.into_iter().map(|(_, _, a)| a).collect()
}
