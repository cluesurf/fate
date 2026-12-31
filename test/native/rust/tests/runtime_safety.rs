// Zero-panic and unsafe-invariant verification suite for shipped Rust runtime shims
// (`deck/base/code/native/rust/runtime/*.rs`). Includes every audited shim directly from
// source so tests exercise the exact shipped code against malformed and boundary inputs.
#![allow(dead_code, unused_imports)]

use std::any::Any;
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::future::Future;
use std::rc::Rc;

// ---- Minimal Fate emitted-program stubs required by included shims ----

#[derive(Clone)]
pub struct TermMap<K, V> {
    slot: HashMap<K, usize>,
    entry: Vec<Option<(K, V)>>,
}

impl<K: std::hash::Hash + Eq + Clone, V> TermMap<K, V> {
    pub fn new() -> Self {
        TermMap {
            slot: HashMap::new(),
            entry: Vec::new(),
        }
    }
}

impl<K: std::hash::Hash + Eq + Clone, V> Default for TermMap<K, V> {
    fn default() -> Self {
        Self::new()
    }
}

pub fn __fate_no_kink_prop(_: &dyn Any, _: &str) -> Option<Rc<dyn Any>> {
    None
}

#[derive(Clone)]
pub struct FateException(pub Box<FateRaised>);

#[derive(Clone)]
pub struct FateRaised {
    pub host: String,
    pub form: String,
    pub note: String,
    pub code: String,
    pub time: i64,
    pub mark: i64,
    pub link: Rc<dyn Any>,
    pub base: Rc<dyn Any>,
    pub flow: Vec<std::borrow::Cow<'static, str>>,
    pub kind: &'static str,
    pub prop_reader: fn(&dyn Any, &str) -> Option<Rc<dyn Any>>,
}

pub fn fate_fail(note: impl Into<String>) -> FateException {
    FateException(Box::new(FateRaised {
        host: String::new(),
        form: "failure".to_string(),
        note: note.into(),
        code: String::new(),
        time: 0,
        mark: 500,
        link: Rc::new(()),
        base: Rc::new(()),
        flow: Vec::new(),
        kind: "",
        prop_reader: __fate_no_kink_prop,
    }))
}

pub fn fate_defect(thing: impl Into<String>) -> FateException {
    let text = thing.into();
    FateException(Box::new(FateRaised {
        host: "@fate/base".to_string(),
        form: "defect".to_string(),
        note: text.clone(),
        code: String::new(),
        time: 0,
        mark: 400,
        link: Rc::new(text),
        base: Rc::new(()),
        flow: Vec::new(),
        kind: "",
        prop_reader: __fate_no_kink_prop,
    }))
}

pub fn __fate_unhandled(raised: FateException) -> ! {
    eprintln!("{}: {}", raised.0.form, raised.0.note);
    std::process::exit(1)
}

thread_local! {
    static __FATE_CATCHING: Cell<bool> = const { Cell::new(false) };
    static __FATE_JOB_RAISED: RefCell<Option<FateException>> = const { RefCell::new(None) };
    static __FATE_STEPPING: Cell<bool> = const { Cell::new(false) };
    static __FATE_WAKE: Cell<Option<std::time::Instant>> = const { Cell::new(None) };
}

pub async fn __term_hand_back<T: Send + 'static>(work: impl FnOnce() -> T + Send + 'static) -> T {
    tokio::task::spawn_blocking(work)
        .await
        .expect("blocking task panicked in test harness")
}

pub fn __term_progressed() {}
pub fn __term_wait_ready(_fd: i32, _write: bool) {}
pub fn __term_wait_ring() {}
pub fn __term_ring() {}
pub fn __term_step() {}
pub fn __fate_mark_reactor_wait() {}

pub fn __term_spawn<F: Future<Output = ()> + 'static>(future: F) {
    tokio::task::spawn_local(future);
}

pub async fn __term_sleep(milliseconds: i64) {
    let ms = u64::try_from(milliseconds).unwrap_or(0);
    tokio::time::sleep(std::time::Duration::from_millis(ms)).await;
}

pub fn __term_worker_run(entry: &str) -> String {
    if entry == "echo" {
        if termworker::own_take() {
            let received = termworker::own_taken();
            termworker::own_post(format!("echo:{}", received));
        }
        String::new()
    } else {
        "absence".to_string()
    }
}

// ---- Shipped runtime shims under test ----

include!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../../deck/base/code/native/rust/runtime/rsa.rs"
));
include!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../../deck/base/code/native/rust/runtime/ecdsa.rs"
));
include!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../../deck/base/code/native/rust/runtime/eddsa.rs"
));
include!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../../deck/base/code/native/rust/runtime/x25519.rs"
));
include!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../../deck/base/code/native/rust/runtime/udp.rs"
));
include!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../../deck/base/code/native/rust/runtime/float-array.rs"
));
include!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../../deck/base/code/native/rust/runtime/float64.rs"
));
include!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../../deck/base/code/native/rust/runtime/regex.rs"
));
include!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../../deck/base/code/native/rust/runtime/atomic.rs"
));
include!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../../deck/base/code/native/rust/runtime/calendar.rs"
));
include!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../../deck/base/code/native/rust/runtime/termworker.rs"
));
include!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../../deck/base/code/native/rust/runtime/termbig.rs"
));
include!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../../deck/base/code/native/rust/runtime/tcp.rs"
));
include!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../../deck/base/code/native/rust/runtime/job.rs"
));
include!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../../deck/base/code/native/rust/runtime/websocket-host.rs"
));
include!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../../deck/base/code/native/rust/runtime/simd.rs"
));
include!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../../deck/base/code/native/rust/runtime/machine.rs"
));
include!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../../deck/base/code/native/rust/runtime/terminal.rs"
));
include!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../../deck/base/code/native/rust/runtime/child.rs"
));
include!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../../deck/base/code/native/rust/runtime/system-lock.rs"
));
include!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../../deck/base/code/native/rust/runtime/current.rs"
));
include!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../../deck/base/code/native/rust/runtime/signals.rs"
));
include!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../../deck/base/code/native/rust/runtime/system-ipc.rs"
));

// ---- Negative-control and round-trip tests ----

#[test]
fn rsa_rejects_malformed_inputs_without_panicking() {
    assert!(rsa::generate_private_pem(0).is_err());
    assert!(rsa::generate_private_pem(-2048).is_err());
    assert!(rsa::generate_private_pem(1024).is_err());
    assert!(rsa::generate_private_pem(16384).is_err());

    let bad_pem = "-----BEGIN PRIVATE KEY-----\nnot-valid-base64!!\n-----END PRIVATE KEY-----";
    assert!(rsa::derive_public_pem(bad_pem.to_string()).is_err());
    assert!(rsa::derive_public_pem(String::new()).is_err());

    assert!(rsa::sign_bytes(bad_pem.to_string(), b"hello".to_vec(), "pss".to_string()).is_err());
    assert!(rsa::sign_bytes(bad_pem.to_string(), b"hello".to_vec(), "pkcs1".to_string()).is_err());

    assert!(!rsa::verify_bytes(
        bad_pem.to_string(),
        b"hello".to_vec(),
        vec![1, 2, 3],
        "pss".to_string()
    ));
    assert!(!rsa::verify_bytes(
        bad_pem.to_string(),
        b"hello".to_vec(),
        vec![1, 2, 3],
        "pkcs1".to_string()
    ));

    assert!(rsa::encrypt_bytes(bad_pem.to_string(), b"hello".to_vec(), "oaep".to_string()).is_err());
    assert!(rsa::encrypt_bytes(bad_pem.to_string(), b"hello".to_vec(), "pkcs1".to_string()).is_err());
    assert!(rsa::decrypt_bytes(bad_pem.to_string(), vec![0u8; 256], "oaep".to_string()).is_err());
    assert!(rsa::decrypt_bytes(bad_pem.to_string(), vec![0u8; 256], "pkcs1".to_string()).is_err());
}

#[test]
fn rsa_valid_roundtrip_and_tampered_ciphertext() {
    let private_pem = rsa::generate_private_pem(2048).expect("2048-bit RSA keygen should succeed");
    let public_pem = rsa::derive_public_pem(private_pem.clone()).expect("derive public PEM");

    for padding in ["pss", "pkcs1"] {
        let sig = rsa::sign_bytes(private_pem.clone(), b"fate-message".to_vec(), padding.to_string())
            .expect("sign");
        assert!(rsa::verify_bytes(
            public_pem.clone(),
            b"fate-message".to_vec(),
            sig.clone(),
            padding.to_string()
        ));
        assert!(!rsa::verify_bytes(
            public_pem.clone(),
            b"tampered".to_vec(),
            sig,
            padding.to_string()
        ));
    }

    for padding in ["oaep", "pkcs1"] {
        let mut ct =
            rsa::encrypt_bytes(public_pem.clone(), b"secret".to_vec(), padding.to_string())
                .expect("encrypt");
        let pt = rsa::decrypt_bytes(private_pem.clone(), ct.clone(), padding.to_string())
            .expect("decrypt");
        assert_eq!(pt, b"secret");
        // Truncated ciphertext must always fail cleanly without panicking.
        assert!(rsa::decrypt_bytes(private_pem.clone(), vec![0u8; 16], padding.to_string()).is_err());
        // Flipping ciphertext bytes must fail for OAEP and must never yield the original plaintext.
        let last = ct.len() - 1;
        ct[last] ^= 0xff;
        let tampered = rsa::decrypt_bytes(private_pem.clone(), ct, padding.to_string());
        if padding == "oaep" {
            assert!(tampered.is_err(), "OAEP must reject tampered ciphertext");
        } else if let Ok(bytes) = tampered {
            assert_ne!(bytes, b"secret", "PKCS#1 tampered ciphertext must not recover plaintext");
        }
    }
}

#[test]
fn ecdsa_all_curves_roundtrip_and_negative_controls() {
    assert!(ecdsa::generate_private_pem("unknown-curve".to_string()).is_err());
    assert!(ecdsa::derive_public_pem("garbage".to_string()).is_err());
    assert!(ecdsa::derive_public_pem(String::new()).is_err());

    for curve in ["p256", "p384", "p521", "secp256k1"] {
        assert!(ecdsa::sign_bytes(curve.to_string(), "not-a-pem".to_string(), b"msg".to_vec()).is_err());
        assert!(!ecdsa::verify_bytes(
            curve.to_string(),
            "not-a-pem".to_string(),
            b"msg".to_vec(),
            vec![0x30, 0x00]
        ));

        let priv_pem = ecdsa::generate_private_pem(curve.to_string()).expect("curve keygen");
        let pub_pem = ecdsa::derive_public_pem(priv_pem.clone()).expect("derive public");
        let sig = ecdsa::sign_bytes(curve.to_string(), priv_pem, b"payload".to_vec()).expect("sign");
        assert!(ecdsa::verify_bytes(
            curve.to_string(),
            pub_pem.clone(),
            b"payload".to_vec(),
            sig.clone()
        ));
        assert!(!ecdsa::verify_bytes(
            curve.to_string(),
            pub_pem.clone(),
            b"other".to_vec(),
            sig
        ));
        assert!(!ecdsa::verify_bytes(
            curve.to_string(),
            pub_pem,
            b"payload".to_vec(),
            vec![0u8; 4]
        ));
    }
    assert!(ecdsa::sign_bytes("bad".to_string(), String::new(), Vec::new()).is_err());
    assert!(!ecdsa::verify_bytes("bad".to_string(), String::new(), Vec::new(), Vec::new()));
}

#[test]
fn eddsa_and_x25519_reject_bad_lengths_without_panicking() {
    assert!(eddsa::try_sign(vec![0u8; 0], b"msg".to_vec()).is_err());
    assert!(eddsa::try_sign(vec![0u8; 31], b"msg".to_vec()).is_err());
    assert!(eddsa::try_sign(vec![0u8; 33], b"msg".to_vec()).is_err());
    assert!(eddsa::sign(vec![0u8; 16], b"msg".to_vec()).is_empty());
    assert!(!eddsa::verify(vec![0u8; 10], b"msg".to_vec(), vec![0u8; 64]));
    assert!(!eddsa::verify(vec![0u8; 32], b"msg".to_vec(), vec![0u8; 10]));

    let pair = eddsa::make_key_pair();
    assert_eq!(pair.len(), 64);
    let sig = eddsa::sign(pair[..32].to_vec(), b"hello".to_vec());
    assert_eq!(sig.len(), 64);
    assert!(eddsa::verify(pair[32..].to_vec(), b"hello".to_vec(), sig));

    assert!(x25519::try_shared_secret(vec![0u8; 0], vec![0u8; 32]).is_err());
    assert!(x25519::try_shared_secret(vec![0u8; 32], vec![0u8; 31]).is_err());
    assert!(x25519::try_shared_secret(vec![0u8; 33], vec![0u8; 32]).is_err());
    assert!(x25519::shared_secret(vec![1u8; 5], vec![2u8; 5]).is_empty());

    let alice = x25519::make_key_pair();
    let bob = x25519::make_key_pair();
    let s1 = x25519::shared_secret(alice[..32].to_vec(), bob[32..].to_vec());
    let s2 = x25519::shared_secret(bob[..32].to_vec(), alice[32..].to_vec());
    assert_eq!(s1.len(), 32);
    assert_eq!(s1, s2);
}

#[test]
fn float_array_handles_bad_docks_negative_lengths_and_oob_indices() {
    let wrong_dock: Rc<dyn Any> = Rc::new("not-a-float-array".to_string());
    assert_eq!(float_array::length_float64(wrong_dock.clone()), 0);
    assert_eq!(float_array::get_float64(wrong_dock.clone(), 0), 0.0);
    float_array::set_float64(wrong_dock.clone(), 0, 1.5);
    assert!(float_array::to_list_float64(wrong_dock.clone()).borrow().is_empty());

    assert_eq!(float_array::length_int32(wrong_dock.clone()), 0);
    assert_eq!(float_array::get_int32(wrong_dock.clone(), 0), 0);
    float_array::set_int32(wrong_dock.clone(), 0, 7);
    assert!(float_array::to_list_int32(wrong_dock).borrow().is_empty());

    let neg_f64 = float_array::make_float64(-5);
    assert_eq!(float_array::length_float64(neg_f64.clone()), 0);
    assert_eq!(float_array::get_float64(neg_f64.clone(), -1), 0.0);
    assert_eq!(float_array::get_float64(neg_f64.clone(), 0), 0.0);
    assert_eq!(float_array::get_float64(neg_f64.clone(), i64::MAX), 0.0);
    float_array::set_float64(neg_f64.clone(), -1, 3.25);
    float_array::set_float64(neg_f64, 99, 3.25);

    let neg_i32 = float_array::make_int32(i64::MIN);
    assert_eq!(float_array::length_int32(neg_i32.clone()), 0);
    assert_eq!(float_array::get_int32(neg_i32.clone(), -1), 0);
    assert_eq!(float_array::get_int32(neg_i32.clone(), 0), 0);
    float_array::set_int32(neg_i32, 4, 99);

    let arr = float_array::make_float64(3);
    float_array::set_float64(arr.clone(), 1, 2.5);
    assert_eq!(float_array::get_float64(arr.clone(), 1), 2.5);
    assert_eq!(float_array::get_float64(arr.clone(), 3), 0.0);
    assert_eq!(*float_array::to_list_float64(arr).borrow(), vec![0.0, 2.5, 0.0]);
}

#[test]
fn float64_handles_short_slices_and_roundtrips() {
    assert!(float64::try_from_bytes([]).is_err());
    assert!(float64::try_from_bytes([1, 2, 3, 4, 5, 6, 7]).is_err());
    assert!(float64::from_bytes([1, 2, 3]).is_nan());

    assert!(float64::try_from_single_bytes([]).is_err());
    assert!(float64::try_from_single_bytes([1, 2, 3]).is_err());
    assert!(float64::from_single_bytes([1, 2]).is_nan());

    let encoded = float64::to_bytes(3.141592653589793);
    assert_eq!(float64::from_bytes(&encoded), 3.141592653589793);

    let single = float64::to_single_bytes(1.5);
    assert_eq!(float64::from_single_bytes(&single), 1.5);
    assert!(float64::fits_single(1.5));
    assert!(!float64::fits_single(0.1));
}

#[test]
fn regex_handles_malformed_patterns_and_bounds_without_panicking() {
    assert_eq!(regex::search("[unclosed".to_string(), "abc".to_string(), 0), vec![-2]);
    assert_eq!(regex::search_all("[unclosed".to_string(), "abc".to_string()), vec![-2]);
    assert!(regex::search("a".to_string(), "abc".to_string(), -5).is_empty());
    assert!(regex::search("a".to_string(), "abc".to_string(), 100).is_empty());

    assert_eq!(regex::search("(b)".to_string(), "a😀b".to_string(), 0), vec![2, 3, 2, 3]);
    assert_eq!(regex::search_all("".to_string(), "a😀".to_string()), vec![2, 0, 0, 1, 1, 2, 2]);
}

#[test]
fn atomic_handles_overflow_and_invalid_strings_without_panicking() {
    let high = atomic::make(i64::MAX);
    assert!(atomic::try_increase(high.clone(), 1).is_err());
    assert_eq!(atomic::increase(high.clone(), 1), i64::MAX);
    assert_eq!(atomic::load(high), i64::MAX);

    let low = atomic::make(i64::MIN);
    assert!(atomic::try_increase(low.clone(), -1).is_err());
    assert_eq!(atomic::increase(low.clone(), -1), i64::MIN);
    assert_eq!(atomic::load(low), i64::MIN);

    assert!(atomic::try_make_i64("not-a-number").is_err());
    assert!(atomic::try_make_i64("999999999999999999999999999999").is_err());
    let cell = atomic::make_i64("not-a-number");
    assert_eq!(atomic::load_i64(cell.clone()), "0");

    assert!(atomic::try_store_i64(cell.clone(), "bad").is_err());
    atomic::store_i64(cell.clone(), "42");
    atomic::store_i64(cell.clone(), "bad");
    assert_eq!(atomic::load_i64(cell.clone()), "42");

    assert!(atomic::try_increase_i64(cell.clone(), "bad").is_err());
    assert_eq!(atomic::increase_i64(cell.clone(), "bad"), "42");
    assert_eq!(atomic::increase_i64(cell, "8"), "50");
}

#[test]
fn calendar_handles_extreme_timestamps_and_overflows() {
    let _ = calendar::format(i64::MAX);
    let _ = calendar::format(i64::MIN);
    assert_eq!(calendar::year(i64::MAX), 1970);
    assert_eq!(calendar::parse("not-rfc3339".to_string()), 0);
    assert_eq!(calendar::build(i64::MAX, 99, -1, 0, 0, 0), 0);
    assert_eq!(calendar::add_months(0, i64::MIN), 0);
    assert_eq!(calendar::add_months(0, i64::MAX), 0);
    assert_eq!(calendar::add_years(0, i64::MAX), 0);
    assert_eq!(calendar::add_years(0, i64::MIN), 0);
    assert_eq!(calendar::format(0), "1970-01-01T00:00:00.000Z");
}

#[test]
fn termbig_handles_invalid_parse_wrong_box_and_div_zero() {
    assert!(termbig::try_parse("abc").is_err());
    assert_eq!(termbig::text(termbig::parse("not-digits")), "0");
    assert_eq!(termbig::text(Rc::new("wrong-type".to_string())), "0");

    let ten = termbig::from_int(10);
    let zero = termbig::from_int(0);
    assert_eq!(termbig::text(termbig::divide(ten.clone(), zero.clone())), "0");
    assert_eq!(termbig::text(termbig::remainder(ten, zero)), "0");

    let big = termbig::parse("123456789012345678901234567890");
    let one = termbig::from_int(1);
    assert_eq!(
        termbig::text(termbig::add(big, one)),
        "123456789012345678901234567891"
    );
}

#[test]
fn udp_handles_invalid_bind_addresses_without_panicking() {
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .expect("tokio runtime");
    let local = tokio::task::LocalSet::new();
    local.block_on(&rt, async {
        assert!(udp::try_open(-1, "127.0.0.1".to_string()).await.is_err());
        assert!(udp::try_open(70000, "127.0.0.1".to_string()).await.is_err());
        assert!(udp::try_open(0, "999.999.999.999".to_string()).await.is_err());

        let failed = udp::open(70000, "127.0.0.1".to_string()).await;
        assert!(!udp::is_open(&failed));
        assert_eq!(
            udp::send(failed.clone(), "hi".to_string(), "127.0.0.1".to_string(), 9).await,
            0
        );
        let dgram = udp::receive(failed.clone()).await;
        assert!(dgram.data.is_empty());
        assert_eq!(dgram.port, 0);
        udp::close(failed).await;

        let ok_sock = udp::try_open(0, "127.0.0.1".to_string()).await.expect("bind loopback");
        assert!(udp::is_open(&ok_sock));
        let bound_port = ok_sock.local_addr().expect("local_addr").port() as i64;
        let sent = udp::send(
            ok_sock.clone(),
            "ping".to_string(),
            "127.0.0.1".to_string(),
            bound_port,
        )
        .await;
        assert_eq!(sent, 4);
        // Yield briefly so the loopback datagram is already queued in the kernel socket buffer
        // before calling `udp::receive` under the minimal Tokio test stub.
        tokio::time::sleep(std::time::Duration::from_millis(10)).await;
        let received = tokio::time::timeout(
            std::time::Duration::from_secs(2),
            udp::receive(ok_sock.clone()),
        )
        .await
        .expect("udp::receive timed out on loopback datagram");
        assert_eq!(received.data, "ping");
        assert_eq!(received.port, bound_port);
        udp::close(ok_sock).await;
    });
}

#[test]
fn tcp_opened_on_err_returns_closed_placeholder_without_panicking() {
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .expect("tokio runtime");
    let local = tokio::task::LocalSet::new();
    local.block_on(&rt, async {
        let conn = tcp::opened::<tcp::Connection>(Err("refused".to_string()));
        assert_eq!(tcp::read(conn.clone()).await, "");
        assert_eq!(tcp::write(conn.clone(), "abc".to_string()).await, 0);
        tcp::close(conn).await;

        let listener = tcp::opened::<tcp::Listener>(Err("refused".to_string()));
        assert_eq!(tcp::bound_port(listener.clone()), 0);
        assert!(!tcp::is_secure(listener.clone()));
        let accepted = tcp::accept(listener.clone()).await;
        assert_eq!(tcp::read(accepted).await, "");
        tcp::close_server(listener).await;
    });
}

#[test]
fn job_websocket_and_worker_negative_controls() {
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .expect("tokio runtime");
    let local = tokio::task::LocalSet::new();
    local.block_on(&rt, async {
        let spawned = job::spawn(Rc::new(|| Box::pin(async { Rc::new(42i64) as Rc<dyn Any> })));
        job::settle(spawned.clone()).await;
        assert_eq!(job::try_result::<i64>(spawned.clone()), Some(42));
        assert_eq!(job::try_result::<String>(spawned), None);

        let dummy: Rc<dyn Any> = Rc::new(());
        websocket_host::on_message(dummy.clone(), Rc::new(|_| {}), Rc::new(|_| {}));
        websocket_host::on_close(dummy.clone(), Rc::new(|_, _| {}));
        websocket_host::on_error(dummy.clone(), Rc::new(|_| {}));
        websocket_host::broadcast(dummy.clone(), "hi".to_string());
        let server_dock = websocket_host::listen(0, Rc::new(|_, _| {})).await;
        websocket_host::close_server(server_dock).await;
        assert!(!websocket_host::is_open(dummy));

        assert!(!termworker::own_take());
        assert_eq!(termworker::own_taken(), "");
        termworker::own_post("ignored".to_string());

        let w = termworker::start("echo".to_string());
        termworker::post(w.clone(), "hello".to_string());
        assert!(termworker::take(w.clone()).await);
        assert_eq!(termworker::taken(w.clone()), "echo:hello");
        termworker::close(w.clone());
        assert_eq!(termworker::join(w).await, "");
    });
}

#[test]
fn simd_and_system_unsafe_boundaries_verify_cleanly() {
    let a = simd::f32x4_from_lanes(1.0, 2.0, 3.0, 4.0);
    let b = simd::f32x4_splat(2.0);
    assert_eq!(simd::f32x4_dot(a, b), 20.0);
    assert_eq!(simd::f32x4_lane(a, -1), 0.0);
    assert_eq!(simd::f32x4_lane(a, 99), 0.0);

    let d1 = simd::f64x2_from_lanes(3.0, 4.0);
    let d2 = simd::f64x2_splat(2.0);
    assert_eq!(simd::f64x2_dot(d1, d2), 14.0);

    let i1 = simd::i32x4_from_lanes(1, 2, 3, 4);
    let i2 = simd::i32x4_splat(3);
    assert_eq!(simd::i32x4_dot(i1, i2), 30);

    let u1 = simd::u8x16_splat(10);
    let u2 = simd::u8x16_splat(5);
    assert_eq!(simd::u8x16_horizontal_sum(simd::u8x16_add(u1, u2)), 240);
    assert_eq!(simd::u8x16_equal_mask(u1, u1), 0xffff);

    // Unsafe FFI wrappers: negative controls and smoke checks
    assert!(!system_lock::is_process_alive(0));
    assert!(!system_lock::is_process_alive(-1));
    assert!(!system_lock::is_process_alive(i64::MAX));
    assert!(system_lock::is_process_alive(system_lock::current_process_id()));
    assert!(!system_lock::release_lock(-1));
    assert!(!system_lock::release_lock(0));
    assert_eq!(system_lock::try_acquire_lock("bad\0path", true, "meta"), -1);

    child_runtime::stop(Rc::new(()));
    assert_eq!(child_runtime::wait(Rc::new(())), -1);

    let _ = machine::hostname();
    let _ = machine::load_average();
    let _ = machine::total_memory();
    assert!(terminal::columns() > 0);
    assert!(terminal::rows() > 0);
    assert_eq!(signals::take(), 0);
    assert_eq!(current::listening("unknown".to_string()), 0);
}

#[test]
fn system_lock_roundtrip_and_system_ipc_negative_controls() {
    let lock_path = std::env::temp_dir().join(format!(
        "fate-runtime-safety-lock-{}.lock",
        std::process::id()
    ));
    let lock_str = lock_path.to_string_lossy().to_string();
    let handle = system_lock::try_acquire_lock(&lock_str, true, "owner=runtime-safety");
    assert!(handle > 0, "expected valid exclusive lock handle");
    assert_eq!(system_lock::read_lock_metadata(&lock_str), "owner=runtime-safety");
    assert!(system_lock::release_lock(handle));
    assert!(!system_lock::release_lock(handle));
    assert!(system_lock::remove_stale_lock_file(&lock_str));

    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .expect("tokio runtime");
    let local = tokio::task::LocalSet::new();
    local.block_on(&rt, async {
        assert_eq!(system_ipc::accept(-1, 1).await, 0);
        assert_eq!(system_ipc::write(-1, b"nope").await, -1);
        assert!(system_ipc::read(-1, 16, 1).await.is_empty());
        assert!(system_ipc::read(1, -16, 1).await.is_empty());
        assert!(!system_ipc::close_connection(-1).await);
        assert!(!system_ipc::close_server(-1).await);
    });
}
