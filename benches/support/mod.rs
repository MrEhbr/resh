use std::{fs, path::Path};

use criterion::profiler::Profiler;
use pprof::{ProfilerGuard, protos::Message};

/// Samples a benchmark under `--profile-time` and writes `profile.pb` beside its report.
#[derive(Default)]
pub(crate) struct PprofProfiler(Option<ProfilerGuard<'static>>);

impl Profiler for PprofProfiler {
    fn start_profiling(&mut self, _benchmark_id: &str, _benchmark_dir: &Path) {
        self.0 = Some(ProfilerGuard::new(1000).expect("profiler starts"));
    }

    fn stop_profiling(&mut self, _benchmark_id: &str, benchmark_dir: &Path) {
        let Some(guard) = self.0.take() else { return };
        let profile = guard.report().build().expect("report builds").pprof().expect("report encodes");
        fs::create_dir_all(benchmark_dir).expect("benchmark dir is writable");
        fs::write(benchmark_dir.join("profile.pb"), profile.write_to_bytes().expect("profile encodes"))
            .expect("profile is writable");
    }
}
