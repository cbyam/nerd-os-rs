//! Conformance of the Stratum v2 code against the Stratum Reference
//! Implementation (SRI): the messages the miner sends are decoded by SRI and
//! must re-encode to the same bytes, the messages a pool sends are encoded
//! by SRI and parsed here, the Noise initiator completes a handshake with
//! SRI's responder and both sides read each other's frames, and jobs built by
//! SRI go through the session to shares SRI can read.
//!
//! The SRI crates are dev-dependencies only (Cargo.toml), pinned to the
//! versions of the pool the firmware is tested against.

use std::time::Duration;

use binary_sv2::{from_bytes, to_bytes, Seq0255, Sv2Option, B032, B064K, U256};
use common_messages_sv2::{Protocol, SetupConnection, SetupConnectionSuccess};
use mining_sv2::{
    NewExtendedMiningJob, NewMiningJob, OpenExtendedMiningChannel,
    OpenExtendedMiningChannelSuccess, OpenStandardMiningChannel, OpenStandardMiningChannelSuccess,
    SetExtranoncePrefix, SetNewPrevHash, SetTarget, SubmitSharesError, SubmitSharesExtended,
    SubmitSharesStandard, SubmitSharesSuccess,
};
use noise_sv2::Responder;
use rand::{rngs::StdRng, SeedableRng};

use rust_core::pool::stratum_v2::noise::{Cipher, Handshake, HandshakeError, ACT2_LEN};
use rust_core::pool::stratum_v2::protocol::{self as p, FRAME_HEADER_SIZE};
use rust_core::pool::stratum_v2::session::{Event, Session};
use rust_core::security::secp::Context;

const NOW: u32 = 1_764_400_000;

/// (extension_type, msg_type, payload) of a frame built by the miner.
fn split(frame: &[u8]) -> (u16, u8, Vec<u8>) {
    let h = p::parse_frame_header(frame[..FRAME_HEADER_SIZE].try_into().unwrap());
    let payload = frame[FRAME_HEADER_SIZE..].to_vec();
    assert_eq!(h.msg_length as usize, payload.len(), "frame length field");
    (h.extension_type, h.msg_type, payload)
}

/// Extension type of a message without extension, with SRI's channel bit.
fn ext(channel_bit: bool) -> u16 {
    const_sv2::EXTENSION_TYPE_NO_EXTENSION | if channel_bit { 0x8000 } else { 0 }
}

fn u256(b: [u8; 32]) -> U256<'static> {
    U256::from(b)
}

fn b032(b: &[u8]) -> B032<'static> {
    B032::try_from(b.to_vec()).unwrap()
}

fn sri<T: binary_sv2::Serialize + binary_sv2::GetSize>(m: T) -> Vec<u8> {
    to_bytes(m).unwrap()
}

// ---- miner -> pool: SRI decodes, re-encodes to the same bytes ----

#[test]
fn setup_connection() {
    let frame = p::setup_connection(
        b"pool.local",
        3336,
        b"NerdQAxe++",
        b"BM1370",
        b"v1.2.3",
        b"dev-7",
        1 << 2,
    )
    .unwrap();
    let (e, t, mut payload) = split(&frame);
    assert_eq!(e, ext(const_sv2::CHANNEL_BIT_SETUP_CONNECTION));
    assert_eq!(t, const_sv2::MESSAGE_TYPE_SETUP_CONNECTION);
    let original = payload.clone();
    let m: SetupConnection = from_bytes(&mut payload).unwrap();
    assert!(matches!(m.protocol, Protocol::MiningProtocol));
    assert_eq!((m.min_version, m.max_version), (2, 2));
    assert_eq!(m.flags, 1 << 2);
    assert_eq!(m.endpoint_host.as_bytes(), b"pool.local");
    assert_eq!(m.endpoint_port, 3336);
    assert_eq!(m.vendor.as_bytes(), b"NerdQAxe++");
    assert_eq!(m.hardware_version.as_bytes(), b"BM1370");
    assert_eq!(m.firmware.as_bytes(), b"v1.2.3");
    assert_eq!(m.device_id.as_bytes(), b"dev-7");
    assert_eq!(sri(m), original);
}

#[test]
fn open_standard_mining_channel() {
    let frame = p::open_standard_mining_channel(1, b"bc1qminer.worker", 5.6e12);
    let (e, t, mut payload) = split(&frame);
    assert_eq!(e, ext(const_sv2::CHANNEL_BIT_OPEN_STANDARD_MINING_CHANNEL));
    assert_eq!(t, const_sv2::MESSAGE_TYPE_OPEN_STANDARD_MINING_CHANNEL);
    let original = payload.clone();
    let m: OpenStandardMiningChannel = from_bytes(&mut payload).unwrap();
    assert_eq!(m.request_id, 1);
    assert_eq!(m.user_identity.as_bytes(), b"bc1qminer.worker");
    assert_eq!(m.nominal_hash_rate, 5.6e12);
    assert_eq!(m.max_target.to_array(), [0xff; 32]);
    assert_eq!(sri(m), original);
}

#[test]
fn open_extended_mining_channel() {
    let frame = p::open_extended_mining_channel(1, b"bc1qminer.worker", 5.6e12, 6);
    let (e, t, mut payload) = split(&frame);
    assert_eq!(e, ext(const_sv2::CHANNEL_BIT_OPEN_EXTENDED_MINING_CHANNEL));
    assert_eq!(t, const_sv2::MESSAGE_TYPE_OPEN_EXTENDED_MINING_CHANNEL);
    let original = payload.clone();
    let m: OpenExtendedMiningChannel = from_bytes(&mut payload).unwrap();
    assert_eq!(m.request_id, 1);
    assert_eq!(m.user_identity.as_bytes(), b"bc1qminer.worker");
    assert_eq!(m.nominal_hash_rate, 5.6e12);
    assert_eq!(m.max_target.to_array(), [0xff; 32]);
    assert_eq!(m.min_extranonce_size, 6);
    assert_eq!(sri(m), original);
}

#[test]
fn submit_shares_standard() {
    let frame = p::submit_shares_standard(7, 42, 1001, 0xdead_beef, NOW, 0x2000_4000);
    let (e, t, mut payload) = split(&frame);
    assert_eq!(e, ext(const_sv2::CHANNEL_BIT_SUBMIT_SHARES_STANDARD));
    assert_eq!(t, const_sv2::MESSAGE_TYPE_SUBMIT_SHARES_STANDARD);
    let original = payload.clone();
    let m: SubmitSharesStandard = from_bytes(&mut payload).unwrap();
    assert_eq!(
        (
            m.channel_id,
            m.sequence_number,
            m.job_id,
            m.nonce,
            m.ntime,
            m.version
        ),
        (7, 42, 1001, 0xdead_beef, NOW, 0x2000_4000)
    );
    assert_eq!(sri(m), original);
}

#[test]
fn submit_shares_extended() {
    let en = [1, 2, 3, 4, 5, 6];
    let frame = p::submit_shares_extended(7, 42, 1001, 0xdead_beef, NOW, 0x2000_4000, &en);
    let (e, t, mut payload) = split(&frame);
    assert_eq!(e, ext(const_sv2::CHANNEL_BIT_SUBMIT_SHARES_EXTENDED));
    assert_eq!(t, const_sv2::MESSAGE_TYPE_SUBMIT_SHARES_EXTENDED);
    let original = payload.clone();
    let m: SubmitSharesExtended = from_bytes(&mut payload).unwrap();
    assert_eq!(
        (
            m.channel_id,
            m.sequence_number,
            m.job_id,
            m.nonce,
            m.ntime,
            m.version
        ),
        (7, 42, 1001, 0xdead_beef, NOW, 0x2000_4000)
    );
    assert_eq!(m.extranonce.as_bytes(), en);
    assert_eq!(sri(m), original);
}

// ---- pool -> miner: SRI encodes, the parsers read it ----

fn target(diff1_shift: usize) -> [u8; 32] {
    let mut t = [0u8; 32];
    t[26 - diff1_shift..28 - diff1_shift].copy_from_slice(&[0xff, 0xff]);
    t
}

#[test]
fn setup_connection_success() {
    let m = SetupConnectionSuccess {
        used_version: 2,
        flags: 0b10,
    };
    assert_eq!(p::setup_connection_success(&sri(m)), Some((2, 0b10)));
}

#[test]
fn open_standard_mining_channel_success() {
    let m = OpenStandardMiningChannelSuccess {
        request_id: 1,
        channel_id: 7,
        target: u256(target(1)),
        extranonce_prefix: b032(&[0xaa; 8]),
        group_channel_id: 99,
    };
    let b = sri(m);
    let s = p::open_channel_success(&b, false).unwrap();
    assert_eq!((s.request_id, s.channel_id, s.group_channel_id), (1, 7, 99));
    assert_eq!(s.target, target(1));
    assert_eq!(s.extranonce_prefix, [0xaa; 8]);
}

#[test]
fn open_extended_mining_channel_success() {
    let m = OpenExtendedMiningChannelSuccess {
        request_id: 1,
        channel_id: 7,
        target: u256(target(1)),
        extranonce_size: 8,
        extranonce_prefix: b032(&[0xbb; 4]),
        group_channel_id: 99,
    };
    let b = sri(m);
    let s = p::open_channel_success(&b, true).unwrap();
    assert_eq!((s.request_id, s.channel_id, s.group_channel_id), (1, 7, 99));
    assert_eq!(s.extranonce_size, 8);
    assert_eq!(s.extranonce_prefix, [0xbb; 4]);
}

fn sri_new_mining_job(job_id: u32, min_ntime: Option<u32>) -> Vec<u8> {
    sri(NewMiningJob {
        channel_id: 7,
        job_id,
        min_ntime: Sv2Option::new(min_ntime),
        version: 0x2000_0000,
        merkle_root: u256([0x11; 32]),
    })
}

#[test]
fn new_mining_job() {
    for min_ntime in [Some(NOW), None] {
        let j = p::new_mining_job(&sri_new_mining_job(5, min_ntime)).unwrap();
        assert_eq!((j.channel_id, j.job_id, j.min_ntime), (7, 5, min_ntime));
        assert_eq!(j.version, 0x2000_0000);
        assert_eq!(j.merkle_root, [0x11; 32]);
    }
}

fn sri_extended_job(job_id: u32, min_ntime: Option<u32>, branches: usize) -> Vec<u8> {
    let path: Vec<U256> = (0..branches).map(|i| u256([i as u8; 32])).collect();
    sri(NewExtendedMiningJob {
        channel_id: 7,
        job_id,
        min_ntime: Sv2Option::new(min_ntime),
        version: 0x2000_0000,
        version_rolling_allowed: true,
        merkle_path: Seq0255::new(path).unwrap(),
        coinbase_tx_prefix: B064K::try_from(vec![0x01; 42]).unwrap(),
        coinbase_tx_suffix: B064K::try_from(vec![0x02; 300]).unwrap(),
    })
}

#[test]
fn new_extended_mining_job() {
    for (min_ntime, branches) in [(None, 0), (Some(NOW), 12)] {
        let b = sri_extended_job(9, min_ntime, branches);
        let j = p::new_extended_mining_job(&b).unwrap();
        assert_eq!((j.channel_id, j.job_id, j.min_ntime), (7, 9, min_ntime));
        assert_eq!(j.version, 0x2000_0000);
        assert!(j.version_rolling_allowed);
        assert_eq!(j.merkle_path.len(), branches);
        for (i, b) in j.merkle_path.iter().enumerate() {
            assert_eq!(*b, [i as u8; 32]);
        }
        assert_eq!(j.coinbase_prefix, [0x01; 42]);
        assert_eq!(j.coinbase_suffix, [0x02; 300]);
    }
}

fn sri_prev_hash(job_id: u32) -> Vec<u8> {
    sri(SetNewPrevHash {
        channel_id: 7,
        job_id,
        prev_hash: u256([0x33; 32]),
        min_ntime: NOW,
        nbits: 0x1702_8c61,
    })
}

#[test]
fn set_new_prev_hash() {
    assert_eq!(
        p::set_new_prev_hash(&sri_prev_hash(9)),
        Some((7, 9, [0x33; 32], NOW, 0x1702_8c61))
    );
}

#[test]
fn set_target_and_extranonce_prefix() {
    let b = sri(SetTarget {
        channel_id: 7,
        maximum_target: u256(target(2)),
    });
    assert_eq!(p::set_target(&b), Some((7, target(2))));
    let b = sri(SetExtranoncePrefix {
        channel_id: 7,
        extranonce_prefix: b032(&[0xcc; 5]),
    });
    assert_eq!(p::set_extranonce_prefix(&b), Some((7, &[0xcc; 5][..])));
}

#[test]
fn submit_shares_success_and_error() {
    let b = sri(SubmitSharesSuccess {
        channel_id: 7,
        last_sequence_number: 41,
        new_submits_accepted_count: 3,
        new_shares_sum: 3_000_000,
    });
    assert_eq!(p::submit_shares_success(&b), Some((7, 3)));
    let b = sri(SubmitSharesError {
        channel_id: 7,
        sequence_number: 42,
        error_code: "difficulty-too-low".try_into().unwrap(),
    });
    assert_eq!(
        p::submit_shares_error(&b),
        Some((7, 42, &b"difficulty-too-low"[..]))
    );
}

// ---- the job path: SRI messages through the session to an SRI-readable share ----

#[test]
fn extended_job_path() {
    let mut s = Session::new(true);
    let setup = sri(SetupConnectionSuccess {
        used_version: 2,
        flags: 0,
    });
    assert!(s.setup_success(const_sv2::MESSAGE_TYPE_SETUP_CONNECTION_SUCCESS, &setup));
    let open = sri(OpenExtendedMiningChannelSuccess {
        request_id: 1,
        channel_id: 7,
        target: u256(target(1)),
        extranonce_size: 6,
        extranonce_prefix: b032(&[0xbb; 4]),
        group_channel_id: 99,
    });
    assert!(s.open_channel_success(
        const_sv2::MESSAGE_TYPE_OPEN_EXTENDED_MINING_CHANNEL_SUCCES,
        &open
    ));

    // The first job is a future job (spec 5.3.16); the prevhash activates it.
    s.handle(
        const_sv2::MESSAGE_TYPE_NEW_EXTENDED_MINING_JOB,
        &sri_extended_job(9, None, 3),
    );
    s.handle(
        const_sv2::MESSAGE_TYPE_MINING_SET_NEW_PREV_HASH,
        &sri_prev_hash(9),
    );
    let job = std::iter::from_fn(|| s.next_event())
        .find_map(|e| match e {
            Event::ExtendedJob {
                job,
                extranonce_size,
                clean,
                ..
            } => Some((job, extranonce_size, clean)),
            _ => None,
        })
        .expect("the prevhash activates the future job");
    let (job, extranonce_size, clean) = job;
    assert_eq!(job.job_id, 9);
    assert_eq!(job.prev_hash, [0x33; 32]);
    assert_eq!((job.ntime, job.nbits), (NOW, 0x1702_8c61));
    assert_eq!(job.extranonce_prefix, [0xbb; 4]);
    assert_eq!(job.merkle_path.len(), 3);
    assert_eq!(extranonce_size, 6);
    assert!(clean);

    // A share for it, as SRI reads it.
    let frame = s
        .submit(b"9", b"010203040506", NOW + 1, 0x1234_5678, 0x2000_4000)
        .unwrap();
    let (e, t, mut payload) = split(&frame);
    assert_eq!(e, ext(const_sv2::CHANNEL_BIT_SUBMIT_SHARES_EXTENDED));
    assert_eq!(t, const_sv2::MESSAGE_TYPE_SUBMIT_SHARES_EXTENDED);
    let m: SubmitSharesExtended = from_bytes(&mut payload).unwrap();
    assert_eq!(
        (
            m.channel_id,
            m.sequence_number,
            m.job_id,
            m.nonce,
            m.ntime,
            m.version
        ),
        (7, 0, 9, 0x1234_5678, NOW + 1, 0x2000_4000)
    );
    assert_eq!(m.extranonce.as_bytes(), [1, 2, 3, 4, 5, 6]);
}

#[test]
fn standard_job_path() {
    let mut s = Session::new(false);
    let open = sri(OpenStandardMiningChannelSuccess {
        request_id: 1,
        channel_id: 7,
        target: u256(target(1)),
        extranonce_prefix: b032(&[0xaa; 8]),
        group_channel_id: 99,
    });
    assert!(s.open_channel_success(
        const_sv2::MESSAGE_TYPE_OPEN_STANDARD_MINING_CHANNEL_SUCCESS,
        &open
    ));
    s.handle(
        const_sv2::MESSAGE_TYPE_NEW_MINING_JOB,
        &sri_new_mining_job(5, None),
    );
    s.handle(
        const_sv2::MESSAGE_TYPE_MINING_SET_NEW_PREV_HASH,
        &sri_prev_hash(5),
    );
    let job = std::iter::from_fn(|| s.next_event())
        .find_map(|e| match e {
            Event::StandardJob { job, .. } => Some(job),
            _ => None,
        })
        .expect("the prevhash activates the future job");
    assert_eq!(job.job_id, 5);
    assert_eq!(job.merkle_root, [0x11; 32]);
    assert_eq!(job.prev_hash, [0x33; 32]);

    let frame = s.submit(b"5", b"", NOW, 1, 0x2000_0000).unwrap();
    let (_, t, mut payload) = split(&frame);
    assert_eq!(t, const_sv2::MESSAGE_TYPE_SUBMIT_SHARES_STANDARD);
    let m: SubmitSharesStandard = from_bytes(&mut payload).unwrap();
    assert_eq!((m.channel_id, m.job_id, m.nonce), (7, 5, 1));
}

// ---- Noise: the initiator against SRI's responder ----

/// An authority key pair: (x-only public key, private key).
fn authority(seed: u8) -> ([u8; 32], [u8; 32]) {
    let secp = secp256k1::Secp256k1::new();
    let private = [seed; 32];
    let kp = secp256k1::Keypair::from_seckey_slice(&secp, &private).unwrap();
    (kp.x_only_public_key().0.serialize(), private)
}

/// A handshake between our initiator and SRI's responder: our transport
/// keys and SRI's codec, or the error of our side.
fn handshake(
    pool_authority: u8,
    expected_authority: Option<u8>,
    now: Option<u32>,
) -> Result<(Cipher, noise_sv2::NoiseCodec), HandshakeError> {
    let (public, private) = authority(pool_authority);
    let mut responder =
        Responder::from_authority_kp(&public, &private, Duration::from_secs(3600)).unwrap();
    let secp = Context::new(&[5; 32]).unwrap();
    let (hs, e_pub) = Handshake::start(&secp, [0x42; 32], &[0x24; 32])?;
    let mut rng = StdRng::seed_from_u64(1);
    let (act2, codec) = responder.step_1_with_now_rng(e_pub, NOW, &mut rng).unwrap();
    assert_eq!(act2.len(), ACT2_LEN);
    let expected = expected_authority.map(|s| authority(s).0);
    let (cipher, cert) = hs.finish(&act2, expected.as_ref(), now)?;
    assert_eq!(cert.valid_from, NOW);
    assert_eq!(cert.not_valid_after, NOW + 3600);
    Ok((cipher, codec))
}

#[test]
fn noise_handshake_and_frames() {
    let (mut cipher, mut codec) = handshake(3, Some(3), Some(NOW + 60)).unwrap();

    // miner -> pool, several frames (the nonces advance on both sides)
    for seq in 0..4 {
        let frame = p::submit_shares_standard(7, seq, 1001, seq, NOW, 0x2000_0000);
        let (mut hdr, payload) = cipher.send.encrypt_frame(&frame).unwrap();
        codec.decrypt(&mut hdr).unwrap();
        assert_eq!(hdr, frame[..FRAME_HEADER_SIZE]);
        let mut payload = payload.unwrap();
        codec.decrypt(&mut payload).unwrap();
        let m: SubmitSharesStandard = from_bytes(&mut payload).unwrap();
        assert_eq!(m.sequence_number, seq);
    }

    // pool -> miner: header and payload encrypted separately, as SRI does
    for job_id in 0..4 {
        let payload = sri_extended_job(job_id, None, 2);
        let mut hdr = p::encode_frame_header(
            ext(const_sv2::CHANNEL_BIT_NEW_EXTENDED_MINING_JOB),
            const_sv2::MESSAGE_TYPE_NEW_EXTENDED_MINING_JOB,
            payload.len() as u32,
        )
        .to_vec();
        codec.encrypt(&mut hdr).unwrap();
        let hdr = cipher
            .recv
            .decrypt_header(hdr.as_slice().try_into().unwrap())
            .expect("header decrypts");
        let h = p::parse_frame_header(&hdr);
        assert_eq!(h.msg_type, const_sv2::MESSAGE_TYPE_NEW_EXTENDED_MINING_JOB);
        assert_eq!(h.extension_type, 0x8000);
        let mut enc = payload.clone();
        codec.encrypt(&mut enc).unwrap();
        let mut out = vec![0u8; h.msg_length as usize];
        assert!(cipher.recv.decrypt_payload(&enc, &mut out));
        assert_eq!(p::new_extended_mining_job(&out).unwrap().job_id, job_id);
    }
}

#[test]
fn noise_without_authority_key() {
    // No key configured: any server is accepted (the firmware warns).
    assert!(handshake(3, None, Some(NOW)).is_ok());
}

#[test]
fn noise_rejects_other_authority() {
    assert_eq!(
        handshake(3, Some(4), Some(NOW)).err(),
        Some(HandshakeError::CertificateSignature)
    );
}

#[test]
fn noise_certificate_validity() {
    // SRI's certificate starts now and lasts the configured hour.
    assert!(handshake(3, Some(3), Some(NOW + 3600)).is_ok());
    assert!(matches!(
        handshake(3, Some(3), Some(NOW + 3600 + 601)),
        Err(HandshakeError::CertificateExpired(_))
    ));
    assert!(matches!(
        handshake(3, Some(3), Some(NOW - 601)),
        Err(HandshakeError::CertificateNotYetValid(_))
    ));
    // Unknown time: the dates are not checked.
    assert!(handshake(3, Some(3), None).is_ok());
}
