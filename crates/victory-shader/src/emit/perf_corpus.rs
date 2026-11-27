//! An offline measure of what translated programs cost (a diagnostic, not a
//! test): every program of a `known-shaders.bin` translated for a host of
//! 32-lane waves, with the census of each one's module (`bitcode::census`).
//!
//! Runs only when `VICTORY_PERF_CORPUS` names the file (and
//! `VICTORY_SHADER_CENSUS` is set, so modules are counted); writes one line
//! per program to `VICTORY_PERF_OUT`: hash, stage, a hash of the DXIL, then
//! the counts in `census::KINDS` order and the wave size it requires (or the error). Runs natively too
//! (`cargo test --release -p victory-shader --lib perf_corpus`), as the
//! translation needs no device.

/// `VICTORY_PERF_ISA=<file>` with [`perf_corpus`]'s variables: instead of translating, counts
/// the console instructions of the programs by name (one line each, count then name).
#[test]
fn perf_isa() {
    let (Some(file), Some(out)) = (std::env::var_os("VICTORY_PERF_CORPUS"), std::env::var_os("VICTORY_PERF_ISA")) else {
        return;
    };
    let only: Option<std::collections::HashSet<String>> =
        std::env::var("VICTORY_PERF_ONLY_FILE").ok().map(|f| {
            std::fs::read_to_string(f).unwrap().lines().filter_map(|l| l.split_whitespace().next().map(str::to_owned)).collect()
        });
    let data = std::fs::read(file).unwrap();
    let mut counts: std::collections::HashMap<String, (u64, u64)> = Default::default();
    let mut at = 0;
    while at + 37 <= data.len() {
        let hash: String = data[at + 1..at + 9].iter().map(|b| format!("{b:02x}")).collect();
        let n = u32::from_le_bytes(data[at + 33..at + 37].try_into().unwrap()) as usize;
        let b = &data[at + 37..at + 37 + n];
        at += 37 + n;
        if only.as_ref().is_some_and(|o| !o.contains(&hash)) {
            continue;
        }
        let Ok(c) = crate::dxbc::Container::parse(b) else { continue };
        let Some(part) = c.part(crate::dxbc::FourCC::DXIL).or(c.part(crate::dxbc::FourCC::ACCC)) else { continue };
        let Ok(programs) = crate::native_programs(part.data) else { continue };
        for native in &programs {
            let Ok(p) = crate::spill::build(native) else { continue };
            let mut seen = std::collections::HashSet::new();
            if let Ok(pat) = std::env::var("VICTORY_PERF_ISA_WHO")
                && p.blocks.iter().flat_map(|b| &b.insts).any(|i| i.name().contains(pat.as_str()))
            {
                eprintln!("WHO {hash}");
            }
            for i in p.blocks.iter().flat_map(|b| &b.insts) {
                let e = counts.entry(i.name().to_owned()).or_default();
                e.0 += 1;
                if seen.insert(i.name()) {
                    e.1 += 1;
                }
            }
        }
    }
    let mut v: Vec<_> = counts.into_iter().collect();
    v.sort_by(|a, b| b.1.0.cmp(&a.1.0));
    let text: Vec<String> = v.iter().map(|(n, (c, p))| format!("{c}\t{p}\t{n}")).collect();
    std::fs::write(out, text.join("\n") + "\n").unwrap();
}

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
                                // The wave size the program requires (PSV0's maximum; u32::MAX: any).
                                let wave = crate::dxbc::Container::parse(&h.dxil)
                                    .ok()
                                    .and_then(|c| c.part(crate::dxbc::FourCC::PSV0).map(|p| p.data.get(24..28).map_or(0, |d| u32::from_le_bytes(d.try_into().unwrap()))))
                                    .unwrap_or(0);
                                format!("{hash}\t{st}\t{dx:016x}\t{}\t{}\t{wave}", h.dxil.len(), c.join("\t"))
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
