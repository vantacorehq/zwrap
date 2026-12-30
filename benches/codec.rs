use std::time::{Duration, Instant};
use zwrap::{compress_gzip, decompress_gzip, compress_zlib, decompress_zlib};

const ROUNDS: usize = 21;
const BYTES: usize = 1 << 20;

fn percentile(samples: &mut [Duration], p: usize) -> Duration {
    samples.sort_unstable();
    samples[((samples.len() - 1) * p).div_ceil(100)]
}

fn measure(name: &str, input: &[u8], compress: bool) {
    let mut samples = Vec::with_capacity(ROUNDS);
    let mut output_bytes = 0usize;
    for _ in 0..ROUNDS {
        let started = Instant::now();
        let encoded = if compress {
            compress_gzip(input).expect("gzip compression")
        } else {
            compress_zlib(input).expect("zlib compression")
        };
        let decoded = if compress {
            decompress_gzip(&encoded, BYTES).expect("gzip decompression")
        } else {
            decompress_zlib(&encoded, BYTES).expect("zlib decompression")
        };
        samples.push(started.elapsed());
        assert_eq!(decoded, input);
        output_bytes = encoded.len();
        std::hint::black_box(decoded);
    }
    let mut ordered = samples.clone();
    let p50 = percentile(&mut ordered, 50);
    let p99 = percentile(&mut ordered, 99);
    println!(
        "{name}: input_bytes={} compressed_bytes={} throughput_p50={:.1} MiB/s latency_p50={:.3} ms latency_p99={:.3} ms",
        input.len(),
        output_bytes,
        input.len() as f64 / p50.as_secs_f64() / (1024.0 * 1024.0),
        p50.as_secs_f64() * 1e3,
        p99.as_secs_f64() * 1e3,
    );
}

fn main() {
    let mut repetitive = vec![b'A'; BYTES];
    for (index, byte) in repetitive.iter_mut().enumerate() {
        if index % 97 == 0 { *byte = b'B'; }
    }
    let mut pseudo_random = vec![0u8; BYTES];
    let mut state = 0x9e37_79b9u32;
    for byte in &mut pseudo_random {
        state ^= state << 13;
        state ^= state >> 17;
        state ^= state << 5;
        *byte = state as u8;
    }
    println!("zwrap benchmark: rounds={ROUNDS} input_bytes={BYTES} includes roundtrip verification");
    measure("gzip-repetitive", &repetitive, true);
    measure("zlib-repetitive", &repetitive, false);
    measure("gzip-pseudorandom", &pseudo_random, true);
    measure("zlib-pseudorandom", &pseudo_random, false);
}
