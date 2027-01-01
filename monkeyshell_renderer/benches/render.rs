use std::hint::black_box;
use criterion::{BatchSize, BenchmarkId, Criterion, criterion_group, criterion_main};
use monkeyshell_renderer::{GlyphCache, Renderer};

const COLS: [usize; 3] = [80, 120, 200];
const DEFAULT_BG: monkeyshell_vt::Rgb = monkeyshell_vt::Rgb { r: 0, g: 0, b: 0 };

fn plain_cells(cols: usize) -> Vec<monkeyshell_vt::Cell> {
    (0..cols)
        .map(|i| monkeyshell_vt::Cell {
            c: (b'a' + (i % 26) as u8) as char,
            bg: DEFAULT_BG,
            ..monkeyshell_vt::Cell::default()
        })
        .collect()
}

fn mixed_attr_cells(cols: usize) -> Vec<monkeyshell_vt::Cell> {
    (0..cols)
        .map(|i| {
            let mut cell = monkeyshell_vt::Cell {
                c: (b'a' + (i % 26) as u8) as char,
                bg: DEFAULT_BG,
                ..monkeyshell_vt::Cell::default()
            };
            match i % 4 {
                0 => cell.selected = true,
                1 => cell.bold = true,
                2 => cell.underline = true,
                _ => cell.dim = true,
            }
            cell
        })
        .collect()
}

#[allow(clippy::too_many_arguments)]
fn run_build_row(
    glyph_cache: &mut GlyphCache,
    font_system: &mut glyphon::FontSystem,
    swash_cache: &mut glyphon::SwashCache,
    metrics: glyphon::Metrics,
    attrs: &glyphon::Attrs,
    cells: &[monkeyshell_vt::Cell],
    cols: usize,
) {
    let row = Renderer::build_row(
        glyph_cache,
        font_system,
        swash_cache,
        metrics,
        attrs,
        cells,
        0,
        cols,
        10.0,
        20.0,
        16.0,
        DEFAULT_BG,
        1.0,
        false,
        1920.0,
        1080.0,
        None,
        0.0,
        0.0,
    );
    black_box(row);
}

fn bench_build_row(c: &mut Criterion) {
    let mut group = c.benchmark_group("build_row");

    for &cols in &COLS {
        let mut font_system = glyphon::FontSystem::new();
        let metrics = glyphon::Metrics::new(16.0, 20.0);
        let attrs = glyphon::Attrs::new().family(glyphon::Family::Monospace);
        let mut swash_cache = glyphon::SwashCache::new();

        let plain = plain_cells(cols);
        let mixed = mixed_attr_cells(cols);

        let mut warm_plain_cache = GlyphCache::default();
        run_build_row(
            &mut warm_plain_cache,
            &mut font_system,
            &mut swash_cache,
            metrics,
            &attrs,
            &plain,
            cols,
        );
        group.bench_with_input(
            BenchmarkId::new("plain_warm_cache", cols),
            &cols,
            |b, &cols| {
                b.iter(|| {
                    run_build_row(
                        &mut warm_plain_cache,
                        &mut font_system,
                        &mut swash_cache,
                        metrics,
                        &attrs,
                        &plain,
                        cols,
                    );
                });
            },
        );

        let mut warm_mixed_cache = GlyphCache::default();
        run_build_row(
            &mut warm_mixed_cache,
            &mut font_system,
            &mut swash_cache,
            metrics,
            &attrs,
            &mixed,
            cols,
        );
        group.bench_with_input(
            BenchmarkId::new("mixed_attrs_warm_cache", cols),
            &cols,
            |b, &cols| {
                b.iter(|| {
                    run_build_row(
                        &mut warm_mixed_cache,
                        &mut font_system,
                        &mut swash_cache,
                        metrics,
                        &attrs,
                        &mixed,
                        cols,
                    );
                });
            },
        );

        group.bench_with_input(
            BenchmarkId::new("plain_cold_cache", cols),
            &cols,
            |b, &cols| {
                b.iter_batched(
                    GlyphCache::default,
                    |mut glyph_cache| {
                        run_build_row(
                            &mut glyph_cache,
                            &mut font_system,
                            &mut swash_cache,
                            metrics,
                            &attrs,
                            &plain,
                            cols,
                        );
                    },
                    BatchSize::PerIteration,
                );
            },
        );

        group.bench_with_input(
            BenchmarkId::new("mixed_attrs_cold_cache", cols),
            &cols,
            |b, &cols| {
                b.iter_batched(
                    GlyphCache::default,
                    |mut glyph_cache| {
                        run_build_row(
                            &mut glyph_cache,
                            &mut font_system,
                            &mut swash_cache,
                            metrics,
                            &attrs,
                            &mixed,
                            cols,
                        );
                    },
                    BatchSize::PerIteration,
                );
            },
        );
    }

    group.finish();
}

fn code_cells(cols: usize) -> Vec<monkeyshell_vt::Cell> {
    let text = "if (a->b != c && d >= e) { x => y; } // www::path === z !== w <= v";
    text.chars()
        .cycle()
        .take(cols)
        .map(|c| monkeyshell_vt::Cell { c, bg: DEFAULT_BG, ..monkeyshell_vt::Cell::default() })
        .collect()
}

fn bench_ligature_rows(c: &mut Criterion) {
    let family = "JetBrainsMono Nerd Font Mono";
    let (cell_width, cell_height) = Renderer::measure_cell_size(family, 16.0);
    let metrics = glyphon::Metrics::new(16.0, cell_height);
    let mut font_system = glyphon::FontSystem::new();
    let attrs = glyphon::Attrs::new().family(glyphon::Family::Name(family));
    let mut swash_cache = glyphon::SwashCache::new();
    let cells = code_cells(80);
    let mut group = c.benchmark_group("ligature_rows");
    for (name, ligatures) in [("off", false), ("on", true)] {
        let style = monkeyshell_renderer::RowStyle { ligatures, ..monkeyshell_renderer::RowStyle::default() };
        let mut warm = GlyphCache::default();
        group.bench_function(BenchmarkId::new("warm", name), |b| {
            b.iter(|| {
                let row = Renderer::build_row_styled(
                    &mut warm,
                    &mut font_system,
                    &mut swash_cache,
                    metrics,
                    &attrs,
                    black_box(&cells),
                    0,
                    80,
                    cell_width,
                    cell_height,
                    16.0,
                    DEFAULT_BG,
                    1.0,
                    false,
                    1000.0,
                    800.0,
                    None,
                    0.0,
                    0.0,
                    &style,
                );
                black_box(row);
            })
        });
        group.bench_function(BenchmarkId::new("cold", name), |b| {
            b.iter_batched(
                GlyphCache::default,
                |mut cold| {
                    let row = Renderer::build_row_styled(
                        &mut cold,
                        &mut font_system,
                        &mut swash_cache,
                        metrics,
                        &attrs,
                        black_box(&cells),
                        0,
                        80,
                        cell_width,
                        cell_height,
                        16.0,
                        DEFAULT_BG,
                        1.0,
                        false,
                        1000.0,
                        800.0,
                        None,
                        0.0,
                        0.0,
                        &style,
                    );
                    black_box(row);
                },
                BatchSize::SmallInput,
            )
        });
    }
    group.finish();
}

criterion_group!(benches, bench_build_row, bench_ligature_rows);
criterion_main!(benches);
