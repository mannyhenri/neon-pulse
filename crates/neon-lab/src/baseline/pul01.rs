//! PUL-01 reference: plain TCP over loopback (no TLS; that is PUL-01's own work).
//!
//! ```text
//!   sender ── 256 × 1 MiB ──► receiver      throughput = bits / (first write → receiver EOF)
//!   client ── 1 byte ──► echo ── 1 byte ──► client   × 100 (after 10 warm-ups), median RTT
//! ```

use std::io::{Read, Write};
use std::net::{Shutdown, TcpListener, TcpStream};
use std::thread;
use std::time::Instant;

use anyhow::{bail, Context, Result};

use super::{Ctx, Outcome};
use crate::record::Metric;

const CHUNK: usize = 1 << 20;
const CHUNKS: usize = 256;
const RTT_WARMUP: usize = 10;
const RTT_SAMPLES: usize = 100;

pub fn run(_ctx: &Ctx) -> Result<Outcome> {
    let mbps = throughput_mbps()?;
    let rtt_ms = median_rtt_ms()?;
    Ok(Outcome {
        metrics: vec![
            Metric::new("tcp_loopback_throughput_mbps", mbps, "Mbit/s"),
            Metric::new("tcp_loopback_rtt_ms", rtt_ms, "ms"),
        ],
        ..Outcome::default()
    })
}

fn throughput_mbps() -> Result<f64> {
    let listener = TcpListener::bind("127.0.0.1:0").context("binding loopback receiver")?;
    let addr = listener.local_addr()?;
    let receiver = thread::spawn(move || -> std::io::Result<usize> {
        let (mut stream, _) = listener.accept()?;
        let mut buf = vec![0u8; CHUNK];
        let mut total = 0;
        loop {
            match stream.read(&mut buf)? {
                0 => return Ok(total),
                n => total += n,
            }
        }
    });

    let mut sender = TcpStream::connect(addr).context("connecting to loopback receiver")?;
    sender.set_nodelay(true)?;
    let chunk = vec![0xA5u8; CHUNK];
    let start = Instant::now();
    for _ in 0..CHUNKS {
        sender.write_all(&chunk)?;
    }
    sender.shutdown(Shutdown::Write)?;
    let received = receiver
        .join()
        .map_err(|_| anyhow::anyhow!("receiver thread panicked"))??;
    let secs = start.elapsed().as_secs_f64();

    if received != CHUNK * CHUNKS {
        bail!("receiver got {received} bytes, expected {}", CHUNK * CHUNKS);
    }
    Ok(received as f64 * 8.0 / secs / 1e6)
}

fn median_rtt_ms() -> Result<f64> {
    let listener = TcpListener::bind("127.0.0.1:0").context("binding loopback echo")?;
    let addr = listener.local_addr()?;
    let echo = thread::spawn(move || -> std::io::Result<()> {
        let (mut stream, _) = listener.accept()?;
        stream.set_nodelay(true)?;
        let mut byte = [0u8; 1];
        while stream.read(&mut byte)? == 1 {
            stream.write_all(&byte)?;
        }
        Ok(())
    });

    let mut client = TcpStream::connect(addr).context("connecting to loopback echo")?;
    client.set_nodelay(true)?;
    let mut samples = Vec::with_capacity(RTT_SAMPLES);
    let mut byte = [0x5Au8; 1];
    for i in 0..RTT_WARMUP + RTT_SAMPLES {
        let start = Instant::now();
        client.write_all(&byte)?;
        client.read_exact(&mut byte)?;
        if i >= RTT_WARMUP {
            samples.push(start.elapsed().as_secs_f64() * 1e3);
        }
    }
    client.shutdown(Shutdown::Both)?;
    echo.join()
        .map_err(|_| anyhow::anyhow!("echo thread panicked"))??;

    samples.sort_by(f64::total_cmp);
    Ok(samples[samples.len() / 2])
}
