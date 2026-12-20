// ── GhostOps Benchmark Suite ──
// CPU integer, CPU floating-point, memory bandwidth, and stability tests.

use crate::*;
use chrono::Utc;
use std::hint::black_box;
use std::time::Instant;
use tokio::sync::broadcast;

// ── Benchmark Suite ──

pub struct BenchmarkSuite {
    pub event_tx: broadcast::Sender<GhostEvent>,
}

impl BenchmarkSuite {
    /// Create a new BenchmarkSuite with the given event broadcast channel.
    pub fn new(event_tx: broadcast::Sender<GhostEvent>) -> Self {
        Self { event_tx }
    }

    /// Dispatch to the appropriate benchmark based on test_type.
    ///
    /// Supported types: "cpu_integer", "cpu_float", "memory", "stability"
    pub fn run(&self, test_type: &str, duration_secs: u64) -> anyhow::Result<BenchmarkResult> {
        match test_type {
            "cpu_integer" => Ok(self.cpu_integer_benchmark(duration_secs)),
            "cpu_float" => Ok(self.cpu_float_benchmark(duration_secs)),
            "memory" => Ok(self.memory_benchmark(duration_secs as usize)),
            "stability" => Ok(self.stability_test(duration_secs)),
            _ => anyhow::bail!(
                "Unknown benchmark type '{}'. Valid: cpu_integer, cpu_float, memory, stability",
                test_type
            ),
        }
    }

    // ── CPU Integer Benchmark ──
    // Solves N-Queens (N=12) using bitwise backtracking.
    // Score = iterations per second.

    pub fn cpu_integer_benchmark(&self, duration_secs: u64) -> BenchmarkResult {
        let test_name = "CPU Integer (N-Queens)".to_string();
        tracing::info!("Starting {} benchmark for {}s", test_name, duration_secs);

        let _ = self.event_tx.send(GhostEvent::BenchmarkProgress {
            test_name: test_name.clone(),
            progress: 0.0,
        });

        let n: u32 = 12;
        let deadline = std::time::Duration::from_secs(duration_secs);
        let start = Instant::now();
        let mut iterations: u64 = 0;
        let mut last_progress = Instant::now();

        loop {
            let elapsed = start.elapsed();
            if elapsed >= deadline {
                break;
            }

            // Solve N-Queens and prevent optimization
            let solutions = solve_nqueens(n);
            black_box(solutions);
            iterations += 1;

            // Emit progress every 500ms
            if last_progress.elapsed().as_millis() >= 500 {
                let progress = elapsed.as_secs_f32() / duration_secs as f32;
                let _ = self.event_tx.send(GhostEvent::BenchmarkProgress {
                    test_name: test_name.clone(),
                    progress: progress.min(1.0),
                });
                last_progress = Instant::now();
            }
        }

        let total_elapsed = start.elapsed();
        let elapsed_secs = total_elapsed.as_secs_f64();
        let score = if elapsed_secs > 0.0 {
            iterations as f64 / elapsed_secs
        } else {
            0.0
        };

        let _ = self.event_tx.send(GhostEvent::BenchmarkProgress {
            test_name: test_name.clone(),
            progress: 1.0,
        });

        let _ = self.event_tx.send(GhostEvent::BenchmarkComplete {
            test_name: test_name.clone(),
            score,
        });

        tracing::info!(
            "{} complete: {:.2} iterations/sec ({} iterations in {:.2}s)",
            test_name,
            score,
            iterations,
            elapsed_secs
        );

        BenchmarkResult {
            test_name,
            score,
            unit: "iterations/sec".to_string(),
            duration_secs: total_elapsed.as_secs_f64(),
            timestamp: Utc::now().to_rfc3339(),
            details: BenchmarkDetails {
                iterations,
                throughput: Some(score),
                latency_avg_ns: if iterations > 0 {
                    Some(total_elapsed.as_nanos() as f64 / iterations as f64)
                } else {
                    None
                },
                latency_p99_ns: None,
                peak_value: Some(score),
            },
        }
    }

    // ── CPU Float Benchmark ──
    // 64x64 f64 matrix multiplication.
    // Score = GFLOPS (iterations * 2 * 64^3 / elapsed / 1e9).

    pub fn cpu_float_benchmark(&self, duration_secs: u64) -> BenchmarkResult {
        let test_name = "CPU Float (MatMul 64×64)".to_string();
        tracing::info!("Starting {} benchmark for {}s", test_name, duration_secs);

        let _ = self.event_tx.send(GhostEvent::BenchmarkProgress {
            test_name: test_name.clone(),
            progress: 0.0,
        });

        // Initialize matrices
        let mut a = [[0.0f64; 64]; 64];
        let mut b = [[0.0f64; 64]; 64];
        let mut c = [[0.0f64; 64]; 64];

        // Fill with deterministic values
        for i in 0..64 {
            for j in 0..64 {
                a[i][j] = (i * 64 + j) as f64 * 0.001;
                b[i][j] = ((63 - i) * 64 + j) as f64 * 0.001;
            }
        }

        let deadline = std::time::Duration::from_secs(duration_secs);
        let start = Instant::now();
        let mut iterations: u64 = 0;
        let mut last_progress = Instant::now();

        loop {
            let elapsed = start.elapsed();
            if elapsed >= deadline {
                break;
            }

            matmul_64(&a, &b, &mut c);
            black_box(&c);
            iterations += 1;

            // Emit progress every 100 iterations
            if iterations.is_multiple_of(100) && last_progress.elapsed().as_millis() >= 250 {
                let progress = elapsed.as_secs_f32() / duration_secs as f32;
                let _ = self.event_tx.send(GhostEvent::BenchmarkProgress {
                    test_name: test_name.clone(),
                    progress: progress.min(1.0),
                });
                last_progress = Instant::now();
            }
        }

        let total_elapsed = start.elapsed();
        let elapsed_secs = total_elapsed.as_secs_f64();

        // FLOPS = iterations * 2 * N^3 (multiply-add per element)
        let flops = iterations as f64 * 2.0 * 64.0 * 64.0 * 64.0;
        let gflops = if elapsed_secs > 0.0 {
            flops / elapsed_secs / 1e9
        } else {
            0.0
        };

        let _ = self.event_tx.send(GhostEvent::BenchmarkProgress {
            test_name: test_name.clone(),
            progress: 1.0,
        });

        let _ = self.event_tx.send(GhostEvent::BenchmarkComplete {
            test_name: test_name.clone(),
            score: gflops,
        });

        tracing::info!(
            "{} complete: {:.3} GFLOPS ({} iterations in {:.2}s)",
            test_name,
            gflops,
            iterations,
            elapsed_secs
        );

        BenchmarkResult {
            test_name,
            score: gflops,
            unit: "GFLOPS".to_string(),
            duration_secs: total_elapsed.as_secs_f64(),
            timestamp: Utc::now().to_rfc3339(),
            details: BenchmarkDetails {
                iterations,
                throughput: Some(gflops),
                latency_avg_ns: if iterations > 0 {
                    Some(total_elapsed.as_nanos() as f64 / iterations as f64)
                } else {
                    None
                },
                latency_p99_ns: None,
                peak_value: Some(gflops),
            },
        }
    }

    // ── Memory Benchmark ──
    // 3-phase: sequential write, sequential read (sum), and copy.
    // Score = average GB/s across all phases.

    pub fn memory_benchmark(&self, size_mb: usize) -> BenchmarkResult {
        let size_mb = size_mb.clamp(16, 1024);
        let test_name = format!("Memory Bandwidth ({} MB)", size_mb);
        let size_bytes = size_mb * 1024 * 1024;
        tracing::info!(
            "Starting {} benchmark with {} MB buffer",
            test_name,
            size_mb
        );

        let _ = self.event_tx.send(GhostEvent::BenchmarkProgress {
            test_name: test_name.clone(),
            progress: 0.0,
        });

        let start = Instant::now();

        // Phase 1: Sequential Write
        let phase1_start = Instant::now();
        let mut buffer: Vec<u8> = vec![0u8; size_bytes];
        for (i, item) in buffer.iter_mut().enumerate() {
            *item = (i & 0xFF) as u8;
        }
        black_box(&buffer);
        let write_secs = phase1_start.elapsed().as_secs_f64().max(1e-9);
        let write_gbs = (size_bytes as f64) / write_secs / (1024.0 * 1024.0 * 1024.0);

        let _ = self.event_tx.send(GhostEvent::BenchmarkProgress {
            test_name: test_name.clone(),
            progress: 0.33,
        });

        // Phase 2: Sequential Read (sum to prevent optimization)
        let phase2_start = Instant::now();
        let mut sum: u64 = 0;
        for byte in buffer.iter() {
            sum = sum.wrapping_add(*byte as u64);
        }
        black_box(sum);
        let read_secs = phase2_start.elapsed().as_secs_f64().max(1e-9);
        let read_gbs = (size_bytes as f64) / read_secs / (1024.0 * 1024.0 * 1024.0);

        let _ = self.event_tx.send(GhostEvent::BenchmarkProgress {
            test_name: test_name.clone(),
            progress: 0.66,
        });

        // Phase 3: Copy
        let phase3_start = Instant::now();
        let mut buffer_dst: Vec<u8> = vec![0u8; size_bytes];
        buffer_dst.copy_from_slice(&buffer);
        black_box(&buffer_dst);
        let copy_secs = phase3_start.elapsed().as_secs_f64().max(1e-9);
        let copy_gbs = (size_bytes as f64) / copy_secs / (1024.0 * 1024.0 * 1024.0);

        let _ = self.event_tx.send(GhostEvent::BenchmarkProgress {
            test_name: test_name.clone(),
            progress: 1.0,
        });

        let total_elapsed = start.elapsed();
        let avg_gbs = (write_gbs + read_gbs + copy_gbs) / 3.0;

        let _ = self.event_tx.send(GhostEvent::BenchmarkComplete {
            test_name: test_name.clone(),
            score: avg_gbs,
        });

        tracing::info!(
            "{} complete: Write={:.2} GB/s, Read={:.2} GB/s, Copy={:.2} GB/s, Avg={:.2} GB/s",
            test_name,
            write_gbs,
            read_gbs,
            copy_gbs,
            avg_gbs
        );

        BenchmarkResult {
            test_name,
            score: avg_gbs,
            unit: "GB/s".to_string(),
            duration_secs: total_elapsed.as_secs_f64(),
            timestamp: Utc::now().to_rfc3339(),
            details: BenchmarkDetails {
                iterations: 3, // 3 phases
                throughput: Some(avg_gbs),
                latency_avg_ns: None,
                latency_p99_ns: None,
                peak_value: Some(write_gbs.max(read_gbs).max(copy_gbs)),
            },
        }
    }

    // ── Stability Test ──
    // Spawns N tasks per logical core (N-Queens N=11 + matrix multiply),
    // running continuously for the specified duration.
    // Score = seconds completed without error.

    pub fn stability_test(&self, duration_secs: u64) -> BenchmarkResult {
        let test_name = "System Stability Test".to_string();
        tracing::info!(
            "Starting {} for {}s across all cores",
            test_name,
            duration_secs
        );

        let _ = self.event_tx.send(GhostEvent::BenchmarkProgress {
            test_name: test_name.clone(),
            progress: 0.0,
        });

        let num_cores = num_cpus();
        let start = Instant::now();
        let deadline = std::time::Duration::from_secs(duration_secs);

        // Use scoped threads to run work across all cores
        let completed = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let error_count = std::sync::Arc::new(std::sync::atomic::AtomicU64::new(0));
        let total_iterations = std::sync::Arc::new(std::sync::atomic::AtomicU64::new(0));

        // Spawn CPU integer + float stress threads (one per logical core)
        let mut handles: Vec<std::thread::JoinHandle<()>> = (0..num_cores)
            .map(|_| {
                let completed = completed.clone();
                let total_iterations = total_iterations.clone();

                std::thread::spawn(move || {
                    let mut a = [[0.0f64; 64]; 64];
                    let mut b = [[0.0f64; 64]; 64];
                    let mut c = [[0.0f64; 64]; 64];

                    for i in 0..64 {
                        for j in 0..64 {
                            a[i][j] = (i * 64 + j) as f64 * 0.001;
                            b[i][j] = ((63 - i) * 64 + j) as f64 * 0.001;
                        }
                    }

                    while !completed.load(std::sync::atomic::Ordering::Relaxed) {
                        // N-Queens N=11
                        let solutions = solve_nqueens(11);
                        black_box(solutions);

                        // Matrix multiplication
                        matmul_64(&a, &b, &mut c);
                        black_box(&c);

                        total_iterations.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                    }
                })
            })
            .collect();

        // Spawn memory stress thread: repeatedly allocate, fill, and discard 64 MB buffers
        {
            let completed = completed.clone();
            handles.push(std::thread::spawn(move || {
                const BUF_SIZE: usize = 64 * 1024 * 1024; // 64 MB
                while !completed.load(std::sync::atomic::Ordering::Relaxed) {
                    let mut buf = vec![0u8; BUF_SIZE];
                    for (i, item) in buf.iter_mut().enumerate() {
                        *item = (i & 0xFF) as u8;
                    }
                    black_box(&buf);
                    drop(buf);
                }
            }));
        }

        // Progress reporting loop in main thread
        let mut last_progress = Instant::now();
        loop {
            let elapsed = start.elapsed();
            if elapsed >= deadline {
                completed.store(true, std::sync::atomic::Ordering::Relaxed);
                break;
            }

            if last_progress.elapsed().as_millis() >= 500 {
                let progress = elapsed.as_secs_f32() / duration_secs as f32;
                let _ = self.event_tx.send(GhostEvent::BenchmarkProgress {
                    test_name: test_name.clone(),
                    progress: progress.min(1.0),
                });
                last_progress = Instant::now();
            }

            std::thread::sleep(std::time::Duration::from_millis(50));
        }

        // Wait for all threads to finish
        for handle in handles {
            if handle.join().is_err() {
                error_count.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            }
        }

        let total_elapsed = start.elapsed();
        let elapsed_secs = total_elapsed.as_secs_f64();
        let iters = total_iterations.load(std::sync::atomic::Ordering::Relaxed);
        let errors = error_count.load(std::sync::atomic::Ordering::Relaxed);
        let score = elapsed_secs;

        let _ = self.event_tx.send(GhostEvent::BenchmarkProgress {
            test_name: test_name.clone(),
            progress: 1.0,
        });

        let _ = self.event_tx.send(GhostEvent::BenchmarkComplete {
            test_name: test_name.clone(),
            score,
        });

        tracing::info!(
            "{} complete: {:.2}s, {} iterations across {} cores, {} errors",
            test_name,
            elapsed_secs,
            iters,
            num_cores,
            errors
        );

        BenchmarkResult {
            test_name,
            score,
            unit: "seconds".to_string(),
            duration_secs: total_elapsed.as_secs_f64(),
            timestamp: Utc::now().to_rfc3339(),
            details: BenchmarkDetails {
                iterations: iters,
                throughput: if elapsed_secs > 0.0 {
                    Some(iters as f64 / elapsed_secs)
                } else {
                    None
                },
                latency_avg_ns: None,
                latency_p99_ns: None,
                peak_value: Some(score),
            },
        }
    }
}

// ── N-Queens Solver (Bitwise Backtracking) ──

/// Solve the N-Queens problem using bitwise backtracking.
/// Returns the total number of valid solutions for an NxN board.
pub fn solve_nqueens(n: u32) -> u64 {
    if n == 0 || n >= 32 {
        return 0;
    }
    let all = (1u32 << n) - 1;
    let mut count: u64 = 0;
    nqueens_recurse(all, 0, 0, 0, &mut count);
    count
}

/// Recursive bitwise backtracking for N-Queens.
///
/// - `all`: bitmask with N lowest bits set (represents all columns)
/// - `cols`: columns already occupied
/// - `diag1`: left diagonals occupied
/// - `diag2`: right diagonals occupied
/// - `count`: accumulator for solution count
fn nqueens_recurse(all: u32, cols: u32, diag1: u32, diag2: u32, count: &mut u64) {
    if cols == all {
        *count += 1;
        return;
    }

    let mut available = all & !(cols | diag1 | diag2);
    while available != 0 {
        let bit = available.isolate_lowest_one();
        available &= available - 1; // clear lowest set bit
        nqueens_recurse(
            all,
            cols | bit,
            (diag1 | bit) << 1,
            (diag2 | bit) >> 1,
            count,
        );
    }
}

// ── Matrix Multiplication (64x64, ikj order) ──

/// Perform 64x64 matrix multiplication: C = A * B
/// Uses ikj loop order for better cache locality.
pub fn matmul_64(a: &[[f64; 64]; 64], b: &[[f64; 64]; 64], c: &mut [[f64; 64]; 64]) {
    // Zero output matrix
    for row in c.iter_mut() {
        for elem in row.iter_mut() {
            *elem = 0.0;
        }
    }

    // ikj order for cache-friendly access
    for i in 0..64 {
        for k in 0..64 {
            let a_ik = a[i][k];
            for j in 0..64 {
                c[i][j] += a_ik * b[k][j];
            }
        }
    }
}

// ── Helper: Detect number of logical CPUs ──

fn num_cpus() -> usize {
    std::thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(4)
}
