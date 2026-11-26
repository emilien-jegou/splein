// Responsibility: Measures process memory attributable to the WGPU renderer stack in isolation.

#[derive(Clone, Copy)]
struct Mem {
    pss: u64,
    clean: u64,
    dirty: u64,
}

impl Mem {
    fn uss(self) -> u64 {
        self.clean + self.dirty
    }
}

/// Reads PSS, private-clean, and private-dirty from `/proc/self/smaps_rollup`.
fn sample() -> Option<Mem> {
    let rollup = std::fs::read_to_string("/proc/self/smaps_rollup").ok()?;
    let field = |name: &str| {
        rollup
            .lines()
            .find(|line| line.starts_with(name))
            .and_then(|line| line.split_whitespace().nth(1))
            .and_then(|kb| kb.parse::<u64>().ok())
            .map(|kb| kb * 1024)
    };
    Some(Mem {
        pss: field("Pss:")?,
        clean: field("Private_Clean:")?,
        dirty: field("Private_Dirty:")?,
    })
}

fn mib(bytes: u64) -> f64 {
    bytes as f64 / 1_048_576.0
}

fn report(label: &str, now: Mem, before: Mem) {
    println!(
        "{label:<16} pss={:>6.1} uss={:>6.1} (clean {:>6.1}, dirty {:>6.1})  delta dirty {:+.1}",
        mib(now.pss),
        mib(now.uss()),
        mib(now.clean),
        mib(now.dirty),
        mib(now.dirty) - mib(before.dirty)
    );
}

fn main() {
    let base = sample().expect("smaps_rollup");
    let gpu = pollster::block_on(riode_engine_wgpu::context::WgpuContext::init_headless(
        800, 600,
    ))
    .expect("headless context");
    let context = sample().expect("smaps_rollup");
    println!(
        "adapter          {} ({:?}, {:?})",
        gpu.adapter_info.name, gpu.adapter_info.backend, gpu.adapter_info.device_type
    );
    report("before context", base, base);
    report("context", context, base);
    let renderer = riode_engine_wgpu::renderer::WgpuRenderer::new(gpu);
    let renderer_mem = sample().expect("smaps_rollup");
    report("renderer", renderer_mem, context);
    println!(
        "engine GPU bytes: {:.1} MiB",
        mib(riode_engine_wgpu::report::process_gpu_bytes())
    );
    if let Ok(seconds) = std::env::var("RIODE_PROBE_SLEEP") {
        let seconds = seconds.parse::<u64>().unwrap_or(0);
        println!("holding for {seconds}s");
        std::thread::sleep(std::time::Duration::from_secs(seconds));
    }
    drop(renderer);
}
