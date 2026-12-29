use std::time::Instant;

use uninrustable_lib::{cache, registry};

fn ms(t: Instant) -> f64 {
    t.elapsed().as_secs_f64() * 1000.0
}

fn main() {
    println!("== UninRustable: medicion de fase 1 ==");
    println!("Ruta de cache: {}", cache::cache_path().display());

    // 1. Escaneo del registro (se repite para ver la variacion).
    let mut runs = Vec::new();
    let mut last_count = 0usize;
    let mut last_roots = Vec::new();
    let mut last_entries = Vec::new();
    for i in 1..=5 {
        let t = Instant::now();
        let (entries, roots) = registry::scan_labelled();
        let total = ms(t);
        println!(
            "Escaneo #{}: {:.2} ms, {} apps",
            i,
            total,
            entries.len()
        );
        last_count = entries.len();
        last_roots = roots;
        last_entries = entries;
        runs.push(total);
    }

    println!("\nDetalle por raiz del ultimo escaneo:");
    for r in &last_roots {
        println!("  {:<14} {:>7.2} ms  ({} claves)", r.label, r.ms, r.keys);
    }

    let min = runs.iter().cloned().fold(f64::INFINITY, f64::min);
    let avg = runs.iter().sum::<f64>() / runs.len() as f64;
    println!("\nEscaneo: min {:.2} ms, promedio {:.2} ms", min, avg);

    // 2. Escritura de la cache.
    let t = Instant::now();
    let written = cache::write(&last_entries, avg);
    let write_ms = ms(t);
    match &written {
        Ok(_) => println!("Escritura de cache: {:.2} ms", write_ms),
        Err(e) => println!("ERROR al escribir cache: {}", e),
    }

    // 3. Lectura de la cache (lo que se muestra al abrir la app).
    let mut read_runs = Vec::new();
    let mut cached_count = 0usize;
    let mut size_bytes = 0u64;
    for i in 1..=5 {
        let t = Instant::now();
        let data = cache::read_timed();
        let total = ms(t);
        read_runs.push(total);
        if let (Some(file), _) = data {
            cached_count = file.entries.len();
            println!("Lectura de cache #{}: {:.2} ms, {} apps", i, total, cached_count);
        } else {
            println!("Lectura de cache #{}: sin cache", i);
        }
    }
    if let Ok(meta) = std::fs::metadata(cache::cache_path()) {
        size_bytes = meta.len();
    }
    let read_min = read_runs.iter().cloned().fold(f64::INFINITY, f64::min);
    let read_avg = read_runs.iter().sum::<f64>() / read_runs.len() as f64;
    println!(
        "\nCache: {:.1} KB, {} apps, lectura min {:.2} ms, promedio {:.2} ms",
        size_bytes as f64 / 1024.0,
        cached_count,
        read_min,
        read_avg
    );
    println!("\nTiempo hasta ver la lista usando cache: ~{:.2} ms (lectura) + pintado de la interfaz", read_avg);
    println!("Escaneo en vivo: ~{:.2} ms ({} apps encontradas)", avg, last_count);
}
