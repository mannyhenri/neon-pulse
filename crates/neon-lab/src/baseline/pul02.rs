//! PUL-02 reference: raw round trip of a seeded 4 MiB byte payload. No envelope, no codec:
//! encode and decode are plain copies, the floor any later codec is measured against.

use std::time::Instant;

use anyhow::{bail, Result};
use rand::{RngCore, SeedableRng};
use rand_chacha::ChaCha8Rng;
use sha2::{Digest, Sha256};

use super::{Ctx, Outcome};
use crate::contract::hex;
use crate::record::Metric;

pub const PAYLOAD_BYTES: usize = 4 << 20;

pub fn run(ctx: &Ctx) -> Result<Outcome> {
    let payload = seeded_payload(ctx.contract.seed);

    // One untimed pass so allocation and page faults do not land in the measurement.
    decode(&encode(&payload));

    let start = Instant::now();
    let bytes = encode(&payload);
    let encode_ms = start.elapsed().as_secs_f64() * 1e3;

    let start = Instant::now();
    let decoded = decode(&bytes);
    let decode_ms = start.elapsed().as_secs_f64() * 1e3;

    if decoded != payload {
        bail!("raw round trip is not byte-identical");
    }
    let mut outcome = Outcome {
        metrics: vec![
            Metric::new("raw_bytes", bytes.len() as f64, "B"),
            Metric::new("encode_ms", encode_ms, "ms"),
            Metric::new("decode_ms", decode_ms, "ms"),
            Metric::new("roundtrip_equal", 1.0, "bool"),
        ],
        ..Outcome::default()
    };
    outcome
        .extra
        .insert("payload_sha256".into(), hex(&Sha256::digest(&payload)));
    Ok(outcome)
}

pub fn seeded_payload(seed: u64) -> Vec<u8> {
    let mut payload = vec![0; PAYLOAD_BYTES];
    ChaCha8Rng::seed_from_u64(seed).fill_bytes(&mut payload);
    payload
}

pub fn encode(payload: &[u8]) -> Vec<u8> {
    payload.to_vec()
}

pub fn decode(bytes: &[u8]) -> Vec<u8> {
    bytes.to_vec()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn seeded_payload_round_trips_byte_identically() {
        let p = seeded_payload(1234);
        assert_eq!(p.len(), 4_194_304);
        assert_eq!(decode(&encode(&p)), p);
    }

    #[test]
    fn same_seed_same_payload_different_seed_different_payload() {
        assert_eq!(seeded_payload(1234), seeded_payload(1234));
        assert_ne!(seeded_payload(1234), seeded_payload(1235));
    }
}
