//! An offline measure of what translated programs cost (a diagnostic, not a
//! test): every program of a `known-shaders.bin` translated for a host of
//! 32-lane waves, with the census of each one's module (`bitcode::census`).
//!
//! Runs only when `VICTORY_PERF_CORPUS` names the file (and
//! `VICTORY_SHADER_CENSUS` is set, so modules are counted); writes one line
//! per program to `VICTORY_PERF_OUT`: hash, stage, a hash of the DXIL, then
//! the counts in `census::KINDS` order (or the error). Runs natively too
//! (`cargo test --release -p victory-shader --lib perf_corpus`), as the
//! translation needs no device.

#[test]
fn perf_corpus() {
    let Some(file) = std::env::var_os("VICTORY_PERF_CORPUS") else { return };
    let out = std::env::var_os("VICTORY_PERF_OUT").expect("VICTORY_PERF_OUT");
    let data = std::fs::read(file).unwrap();
    let mut items = Vec::new();
    let mut at = 0;
    while at + 37 <= data.len() {
        let st = data[at];
        let hash: String = data[at + 1..at + 9].iter().map(|b| format!("{b:02x}")).collect();
        let n = u32::from_le_bytes(data[at + 33..at + 37].try_into().unwrap()) as usize;
        if std::env::var("VICTORY_PERF_ONLY").is_ok_and(|o| !o.split(',').any(|o| o == hash)) {
            at += 37 + n;
            continue;
        }
        items.push((st, hash, at + 37, n));
        at += 37 + n;
    }
    let items = std::sync::Arc::new(items);
    let data = std::sync::Arc::new(data);
    let next = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let threads = std::env::var("VICTORY_PERF_THREADS").ok().and_then(|v| v.parse().ok()).unwrap_or(4);
    let mut hs = Vec::new();
    for _ in 0..threads {
        let (items, data, next) = (items.clone(), data.clone(), next.clone());
        hs.push(
            std::thread::Builder::new()
                .stack_size(256 << 20)
                .spawn(move || {
                    super::lower::set_host_max_wave(32);
                    let mut lines = Vec::new();
                    loop {
                        let k = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                        let Some((st, hash, off, n)) = items.get(k) else { break };
                        let b = &data[*off..*off + *n];
                        let r = std::panic::catch_unwind(|| super::translate(b));
                        let line = match r {
                            Ok(Ok(h)) => {
                                let dx = h.dxil.iter().fold(0xcbf2_9ce4_8422_2325u64, |a, &b| {
                                    (a ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3)
                                });
                                let c = super::census::take(&h.dxil).map(|c| c.counts.to_vec()).unwrap_or_default();
                                let c: Vec<String> = c.iter().map(u32::to_string).collect();
                                format!("{hash}\t{st}\t{dx:016x}\t{}\t{}", h.dxil.len(), c.join("\t"))
                            }
                            Ok(Err(e)) => format!("{hash}\t{st}\terr\t{e}"),
                            Err(_) => format!("{hash}\t{st}\tpanic"),
                        };
                        lines.push(line);
                    }
                    lines
                })
                .unwrap(),
        );
    }
    let mut all: Vec<String> = hs.into_iter().flat_map(|h| h.join().unwrap()).collect();
    all.sort();
    std::fs::write(out, all.join("\n") + "\n").unwrap();
}
