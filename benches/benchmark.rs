mod support;

use std::hint::black_box;

use criterion::{Criterion, criterion_group, criterion_main};

use crate::support::PprofProfiler;

fn bench_config_load(c: &mut Criterion) {
    let dir = tempfile::tempdir().expect("temp dir");
    let path = dir.path().join("resh.toml");
    std::fs::write(&path, "").expect("empty config");
    c.bench_function("config load defaults", |b| b.iter(|| resh::config::Config::load(black_box(&path), true)));
}

criterion_group! {
    name = benches;
    config = Criterion::default().with_profiler(PprofProfiler::default());
    targets = bench_config_load
}
criterion_main!(benches);
