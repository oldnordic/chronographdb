use criterion::{criterion_group, criterion_main, BatchSize, BenchmarkId, Criterion, Throughput};
use geographdb_prototype::acceleration::compute_backend::best_available_backend;
use geographdb_prototype::acceleration::compute_backend::BackendKind;
use rand::{Rng, SeedableRng};

const SIZES: &[usize] = &[50_000, 200_000, 1_000_000, 8_000_000];
const WINDOW_LEN: u64 = 750_000;

struct Scenario {
    size: usize,
    px: Vec<f32>,
    py: Vec<f32>,
    pz: Vec<f32>,
    tb: Vec<u64>,
    te: Vec<u64>,
    radius_sq: f32,
    win_begin: u64,
    win_end: u64,
    qx: f32,
    qy: f32,
    qz: f32,
}

impl Scenario {
    fn new(size: usize, seed: u64) -> Self {
        let mut rng = rand::rngs::StdRng::seed_from_u64(seed);
        let mut px = Vec::with_capacity(size);
        let mut py = Vec::with_capacity(size);
        let mut pz = Vec::with_capacity(size);
        for _ in 0..size {
            px.push(rng.gen_range(-1_000.0..1_000.0));
            py.push(rng.gen_range(-1_000.0..1_000.0));
            pz.push(rng.gen_range(-1_000.0..1_000.0));
        }

        let mut tb = Vec::with_capacity(size);
        let mut te = Vec::with_capacity(size);
        for _ in 0..size {
            let start = rng.gen_range(0..1_000_000);
            let duration = rng.gen_range(0..WINDOW_LEN);
            tb.push(start);
            te.push(start + duration);
        }

        Self {
            size,
            px,
            py,
            pz,
            tb,
            te,
            radius_sq: rng.gen_range(10.0..10_000.0),
            win_begin: rng.gen_range(0..250_000),
            win_end: 750_000,
            qx: rng.gen::<f32>(),
            qy: rng.gen::<f32>(),
            qz: rng.gen::<f32>(),
        }
    }
}

fn bench_spatiotemporal(c: &mut Criterion) {
    let mut group = c.benchmark_group("spatiotemporal_masks");
    group.sample_size(10);
    group.noise_threshold(0.05);

    let cpu = best_available_backend(Some(BackendKind::Cpu));
    #[cfg(feature = "simd-backend")]
    let simd = best_available_backend(Some(BackendKind::Simd));

    for &size in SIZES {
        let scenario = Scenario::new(size, size as u64 * 13);

        group.throughput(Throughput::Elements(size as u64));

        group.bench_with_input(BenchmarkId::new("cpu", size), &scenario, |b, scenario| {
            b.iter_batched(
                || vec![0u8; scenario.size],
                |mut mask| {
                    cpu.spatiotemporal_l2_mask(
                        &scenario.px,
                        &scenario.py,
                        &scenario.pz,
                        &scenario.tb,
                        &scenario.te,
                        scenario.qx,
                        scenario.qy,
                        scenario.qz,
                        scenario.radius_sq,
                        scenario.win_begin,
                        scenario.win_end,
                        &mut mask,
                    )
                    .expect("cpu mask");
                },
                BatchSize::LargeInput,
            );
        });

        #[cfg(feature = "simd-backend")]
        {
            group.bench_with_input(BenchmarkId::new("simd", size), &scenario, |b, scenario| {
                b.iter_batched(
                    || vec![0u8; scenario.size],
                    |mut mask| {
                        simd.spatiotemporal_l2_mask(
                            &scenario.px,
                            &scenario.py,
                            &scenario.pz,
                            &scenario.tb,
                            &scenario.te,
                            scenario.qx,
                            scenario.qy,
                            scenario.qz,
                            scenario.radius_sq,
                            scenario.win_begin,
                            scenario.win_end,
                            &mut mask,
                        )
                        .expect("simd mask");
                    },
                    BatchSize::LargeInput,
                );
            });
        }
    }

    group.finish();
}

criterion_group!(benches, bench_spatiotemporal);
criterion_main!(benches);
