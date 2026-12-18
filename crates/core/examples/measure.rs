//! Run with cargo run --release -p lectureright-core --example measure.
//! Uses only a temporary library and (if present) reads cached model files.
use lectureright_core::{
    note::{reading_minutes, sample_study_note},
    storage::Storage,
};
use std::{hint::black_box, time::Instant};
fn measure(label: &str, mut f: impl FnMut(usize)) {
    let mut times = Vec::new();
    for i in 0..=21 {
        let start = Instant::now();
        f(i);
        if i > 0 {
            times.push(start.elapsed().as_micros());
        }
    }
    times.sort();
    println!("{label} median / p95 µs = {} / {}", times[10], times[19]);
}
fn main() -> anyhow::Result<()> {
    let dir = tempfile::tempdir()?;
    let store = Storage::at_root(dir.path().into())?;
    let mut note = sample_study_note();
    for i in 0..200 {
        note.id = format!("sample-{i}");
        store.save_note(&note, Some("test"))?;
    }
    let module = store.load_library()?.modules[0].id.clone();
    measure("startup", |_| {
        black_box(
            Storage::at_root(dir.path().into())
                .unwrap()
                .ensure_sample_note_if_empty()
                .unwrap(),
        );
    });
    measure("rename", |i| {
        black_box(
            store
                .rename_module(&module, &format!("Module {i}"))
                .unwrap(),
        );
    });
    note.sections = (0..20).flat_map(|_| note.sections.clone()).collect();
    measure("20x sample clone + reading time", |_| {
        black_box(reading_minutes(&black_box(note.clone())));
    });
    if let Some(dir) = dirs::cache_dir() {
        let files = ["ggml-small.en-q5_1.bin", "ggml-silero-v6.2.0.bin"]
            .map(|f| dir.join("lectureright/models").join(f));
        if files.iter().all(|p| p.is_file()) {
            use sha2::{Digest, Sha256};
            measure("model hashes", |_| {
                for path in &files {
                    let mut hash = Sha256::new();
                    std::io::copy(&mut std::fs::File::open(path).unwrap(), &mut hash).unwrap();
                    black_box(hash.finalize());
                }
            });
        }
    }
    Ok(())
}
