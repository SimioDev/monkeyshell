use super::*;

pub(crate) const SHAPED_RUN_CACHE_CAPACITY: usize = 4096;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum LigatureCell {
    Plain,
    Covered,
    Glyph { glyph_id: u16, cache_key: glyphon::CacheKey },
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct GlyphInfo {
    pub(crate) start: usize,
    pub(crate) end: usize,
    pub(crate) x: f32,
    pub(crate) w: f32,
    pub(crate) glyph_id: u16,
    pub(crate) font_id: glyphon::fontdb::ID,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum PlanCell {
    Plain,
    Covered,
    Changed(usize),
}

pub(crate) fn is_ligature_candidate(c: char) -> bool {
    c.is_ascii_graphic()
}

fn is_operator(c: char) -> bool {
    c.is_ascii_graphic() && !c.is_ascii_alphanumeric()
}

pub(crate) fn cells_may_ligate(cells: &[monkeyshell_vt::Cell]) -> bool {
    cells.windows(2).any(|pair| is_operator(pair[0].c) && is_operator(pair[1].c))
        || cells.windows(3).any(|triple| triple.iter().all(|cell| cell.c == 'w'))
}

pub(crate) fn same_run_style(a: &monkeyshell_vt::Cell, b: &monkeyshell_vt::Cell) -> bool {
    a.fg == b.fg
        && a.bg == b.bg
        && a.bold == b.bold
        && a.italic == b.italic
        && a.dim == b.dim
        && a.inverse == b.inverse
        && a.selected == b.selected
        && a.underline == b.underline
        && a.strikeout == b.strikeout
}

pub(crate) fn partition_runs(
    row: &[monkeyshell_vt::Cell],
    candidate: impl Fn(usize) -> bool,
    cursor_col: Option<usize>,
) -> Vec<std::ops::Range<usize>> {
    let mut runs = Vec::new();
    let mut start = 0;
    while start < row.len() {
        if !candidate(start) {
            start += 1;
            continue;
        }
        let mut end = start + 1;
        while end < row.len() && candidate(end) && same_run_style(&row[start], &row[end]) {
            end += 1;
        }
        if end - start >= 2 && !cursor_col.is_some_and(|col| (start..end).contains(&col)) {
            runs.push(start..end);
        }
        start = end;
    }
    runs
}

fn close(a: f32, b: f32, tolerance: f32) -> bool {
    (a - b).abs() <= tolerance
}

pub(crate) fn plan_run(advanced: &[GlyphInfo], basic: &[GlyphInfo], chars: usize, cell_width: f32) -> Vec<PlanCell> {
    let plain = vec![PlanCell::Plain; chars];
    if advanced.is_empty() || !cell_width.is_finite() || cell_width <= 0.0 {
        return plain;
    }
    let tolerance = (cell_width * 0.02).max(0.25);
    let mut plan = vec![PlanCell::Plain; chars];
    let mut expected_start = 0;
    for (index, glyph) in advanced.iter().enumerate() {
        if glyph.start != expected_start || glyph.end <= glyph.start || glyph.end > chars {
            return plain;
        }
        let span = glyph.end - glyph.start;
        if !close(glyph.x, glyph.start as f32 * cell_width, tolerance) || !close(glyph.w, span as f32 * cell_width, tolerance) {
            return plain;
        }
        let unchanged = span == 1
            && basic
                .iter()
                .any(|b| b.start == glyph.start && b.end == glyph.end && b.glyph_id == glyph.glyph_id && b.font_id == glyph.font_id);
        if !unchanged {
            plan[glyph.start] = PlanCell::Changed(index);
            for covered in plan.iter_mut().take(glyph.end).skip(glyph.start + 1) {
                *covered = PlanCell::Covered;
            }
        }
        expected_start = glyph.end;
    }
    if expected_start != chars {
        return plain;
    }
    plan
}

fn shape_infos(
    font_system: &mut glyphon::FontSystem,
    metrics: glyphon::Metrics,
    attrs: &glyphon::Attrs,
    text: &str,
    shaping: glyphon::Shaping,
) -> Vec<(GlyphInfo, glyphon::CacheKey)> {
    let mut char_of_byte = vec![0usize; text.len() + 1];
    let mut count = 0;
    for (byte, c) in text.char_indices() {
        for slot in char_of_byte.iter_mut().skip(byte).take(c.len_utf8()) {
            *slot = count;
        }
        count += 1;
    }
    char_of_byte[text.len()] = count;
    let mut buffer = glyphon::Buffer::new(font_system, metrics);
    buffer.set_text(text, attrs, shaping, None);
    buffer.shape_until_scroll(font_system, false);
    let mut infos = Vec::new();
    for run in buffer.layout_runs() {
        for glyph in run.glyphs.iter() {
            let physical = glyph.physical((0.0, 0.0), 1.0);
            infos.push((
                GlyphInfo {
                    start: char_of_byte[glyph.start.min(text.len())],
                    end: char_of_byte[glyph.end.min(text.len())],
                    x: glyph.x + glyph.x_offset,
                    w: glyph.w,
                    glyph_id: glyph.glyph_id,
                    font_id: glyph.font_id,
                },
                physical.cache_key,
            ));
        }
    }
    infos
}

impl Renderer<'_> {
    pub(crate) fn shape_ligature_run(
        font_system: &mut glyphon::FontSystem,
        metrics: glyphon::Metrics,
        attrs: &glyphon::Attrs,
        text: &str,
        cell_width: f32,
    ) -> Vec<LigatureCell> {
        let chars = text.chars().count();
        let advanced = shape_infos(font_system, metrics, attrs, text, glyphon::Shaping::Advanced);
        let basic = shape_infos(font_system, metrics, attrs, text, glyphon::Shaping::Basic);
        let advanced_infos: Vec<GlyphInfo> = advanced.iter().map(|(info, _)| *info).collect();
        let basic_infos: Vec<GlyphInfo> = basic.iter().map(|(info, _)| *info).collect();
        plan_run(&advanced_infos, &basic_infos, chars, cell_width)
            .into_iter()
            .map(|cell| match cell {
                PlanCell::Plain => LigatureCell::Plain,
                PlanCell::Covered => LigatureCell::Covered,
                PlanCell::Changed(index) => {
                    let (info, cache_key) = advanced[index];
                    LigatureCell::Glyph { glyph_id: info.glyph_id, cache_key }
                }
            })
            .collect()
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn plan_row_ligatures(
        glyph_cache: &mut GlyphCache,
        font_system: &mut glyphon::FontSystem,
        metrics: glyphon::Metrics,
        attrs: &glyphon::Attrs,
        row: &[monkeyshell_vt::Cell],
        cell_width: f32,
        cell_height: f32,
        cursor_col: Option<usize>,
    ) -> Vec<LigatureCell> {
        let mut plan = vec![LigatureCell::Plain; row.len()];
        if row.iter().any(|cell| cell.wide_spacer) {
            return plan;
        }
        let candidate = |index: usize| {
            let cell = &row[index];
            !cell.hidden
                && is_ligature_candidate(cell.c)
                && Self::box_drawing_quads(cell.c, cell_width, cell_height).is_none()
        };
        for range in partition_runs(row, candidate, cursor_col) {
            if !cells_may_ligate(&row[range.clone()]) {
                continue;
            }
            let text: String = row[range.clone()].iter().map(|cell| cell.c).collect();
            let first = &row[range.start];
            let style = (first.bold, first.italic, metrics.font_size.to_bits());
            if glyph_cache.shaped_runs.get(&style).is_none_or(|runs| !runs.contains_key(&text)) {
                let mut run_attrs = attrs.clone();
                if first.bold {
                    run_attrs = run_attrs.weight(glyphon::Weight::BOLD);
                }
                if first.italic {
                    run_attrs = run_attrs.style(glyphon::Style::Italic);
                }
                let shaped = Self::shape_ligature_run(font_system, metrics, &run_attrs, &text, cell_width);
                if glyph_cache.shaped_run_count >= SHAPED_RUN_CACHE_CAPACITY {
                    glyph_cache.shaped_runs.clear();
                    glyph_cache.shaped_run_count = 0;
                }
                glyph_cache.shaped_runs.entry(style).or_default().insert(text.clone(), shaped);
                glyph_cache.shaped_run_count += 1;
            }
            if let Some(cells) = glyph_cache.shaped_runs.get(&style).and_then(|runs| runs.get(&text)) {
                for (offset, cell) in cells.iter().enumerate() {
                    plan[range.start + offset] = *cell;
                }
            }
        }
        plan
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn glyph_id_for_shaped(
        glyph_cache: &mut GlyphCache,
        c: char,
        glyph_id: u16,
        cache_key: glyphon::CacheKey,
        font_system: &mut glyphon::FontSystem,
        swash_cache: &mut glyphon::SwashCache,
        attrs: &glyphon::Attrs,
        font_size: f32,
    ) -> Option<u16> {
        glyph_cache.tick += 1;
        let tick = glyph_cache.tick;
        let key: GlyphCacheKey = (c, attrs.weight, attrs.style, font_size.to_bits(), glyph_id as u32 + 1);
        if let Some(&id) = glyph_cache.by_char.get(&key) {
            glyph_cache.last_used[id as usize] = tick;
            return glyph_cache.entries.get(id as usize).and_then(|entry| entry.as_ref()).map(|_| id);
        }
        let rasterized = Self::rasterize_cache_key(font_system, swash_cache, cache_key);
        Self::insert_glyph(glyph_cache, key, rasterized)
    }

    pub(crate) fn rasterize_cache_key(
        font_system: &mut glyphon::FontSystem,
        swash_cache: &mut glyphon::SwashCache,
        cache_key: glyphon::CacheKey,
    ) -> Option<CachedGlyph> {
        let image = swash_cache.get_image_uncached(font_system, cache_key)?;
        if image.placement.width == 0 || image.placement.height == 0 {
            return None;
        }
        let content_type = match image.content {
            glyphon::SwashContent::Color => glyphon::ContentType::Color,
            glyphon::SwashContent::Mask | glyphon::SwashContent::SubpixelMask => glyphon::ContentType::Mask,
        };
        Some(CachedGlyph {
            width: image.placement.width as u16,
            height: image.placement.height as u16,
            left: image.placement.left,
            top: image.placement.top,
            content_type,
            data: image.data,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use monkeyshell_vt::Cell;

    fn font_id() -> glyphon::fontdb::ID {
        glyphon::fontdb::ID::dummy()
    }

    fn info(start: usize, end: usize, cw: f32, glyph_id: u16) -> GlyphInfo {
        GlyphInfo { start, end, x: start as f32 * cw, w: (end - start) as f32 * cw, glyph_id, font_id: font_id() }
    }

    fn cells(text: &str) -> Vec<Cell> {
        text.chars().map(|c| Cell { c, ..Cell::default() }).collect()
    }

    #[test]
    fn runs_split_at_spaces_and_drop_single_cells() {
        let row = cells("a -> b = c");
        let runs = partition_runs(&row, |i| row[i].c != ' ', None);
        assert_eq!(runs, vec![2..4]);
    }

    #[test]
    fn runs_split_when_the_style_changes() {
        let mut row = cells("->=>");
        row[2].fg = monkeyshell_vt::Rgb { r: 1, g: 2, b: 3 };
        row[3].fg = row[2].fg;
        let runs = partition_runs(&row, |_| true, None);
        assert_eq!(runs, vec![0..2, 2..4]);
        row[1].bold = true;
        assert_eq!(partition_runs(&row, |_| true, None), vec![2..4]);
    }

    #[test]
    fn a_run_under_the_cursor_is_not_shaped() {
        let row = cells("a->b");
        assert_eq!(partition_runs(&row, |_| true, Some(2)), Vec::<std::ops::Range<usize>>::new());
        assert_eq!(partition_runs(&row, |_| true, None), vec![0..4]);
    }

    #[test]
    fn only_ascii_graphic_cells_are_candidates() {
        assert!(is_ligature_candidate('-'));
        assert!(is_ligature_candidate('w'));
        assert!(!is_ligature_candidate(' '));
        assert!(!is_ligature_candidate('\u{2192}'));
        assert!(!is_ligature_candidate('\u{4e2d}'));
        assert!(!is_ligature_candidate('\0'));
    }

    #[test]
    fn the_gate_needs_two_adjacent_operators_or_www() {
        assert!(cells_may_ligate(&cells("->")));
        assert!(cells_may_ligate(&cells("a!=b")));
        assert!(cells_may_ligate(&cells("www")));
        assert!(!cells_may_ligate(&cells("foo")));
        assert!(!cells_may_ligate(&cells("a-b")));
        assert!(!cells_may_ligate(&cells("x")));
        assert!(!cells_may_ligate(&cells("ww")));
    }

    #[test]
    fn a_one_to_one_substitution_keeps_each_cell_and_marks_the_changed_ones() {
        let cw = 10.0;
        let basic = vec![info(0, 1, cw, 10), info(1, 2, cw, 11)];
        let advanced = vec![info(0, 1, cw, 90), info(1, 2, cw, 91)];
        assert_eq!(plan_run(&advanced, &basic, 2, cw), vec![PlanCell::Changed(0), PlanCell::Changed(1)]);
    }

    #[test]
    fn identical_shaping_plans_nothing() {
        let cw = 10.0;
        let basic = vec![info(0, 1, cw, 10), info(1, 2, cw, 11)];
        assert_eq!(plan_run(&basic, &basic, 2, cw), vec![PlanCell::Plain, PlanCell::Plain]);
    }

    #[test]
    fn a_multi_char_glyph_covers_its_cells_when_it_is_exactly_n_cells_wide() {
        let cw = 10.0;
        let basic = vec![info(0, 1, cw, 10), info(1, 2, cw, 11), info(2, 3, cw, 12)];
        let advanced = vec![info(0, 3, cw, 95)];
        assert_eq!(plan_run(&advanced, &basic, 3, cw), vec![PlanCell::Changed(0), PlanCell::Covered, PlanCell::Covered]);
    }

    #[test]
    fn a_glyph_that_breaks_the_grid_makes_the_whole_run_fall_back() {
        let cw = 10.0;
        let basic = vec![info(0, 1, cw, 10), info(1, 2, cw, 11), info(2, 3, cw, 12)];
        let mut wide = info(0, 2, cw, 95);
        wide.w = 17.0;
        let advanced = vec![wide, info(2, 3, cw, 12)];
        assert_eq!(plan_run(&advanced, &basic, 3, cw), vec![PlanCell::Plain; 3]);
        let mut shifted = info(1, 2, cw, 96);
        shifted.x += 3.0;
        let advanced = vec![info(0, 1, cw, 10), shifted, info(2, 3, cw, 12)];
        assert_eq!(plan_run(&advanced, &basic, 3, cw), vec![PlanCell::Plain; 3]);
    }

    #[test]
    fn clusters_that_skip_or_overrun_the_run_fall_back() {
        let cw = 10.0;
        let basic = vec![info(0, 1, cw, 10), info(1, 2, cw, 11)];
        assert_eq!(plan_run(&[info(1, 2, cw, 5)], &basic, 2, cw), vec![PlanCell::Plain; 2]);
        assert_eq!(plan_run(&[info(0, 1, cw, 5)], &basic, 2, cw), vec![PlanCell::Plain; 2]);
        assert_eq!(plan_run(&[info(0, 3, cw, 5)], &basic, 2, cw), vec![PlanCell::Plain; 2]);
        assert_eq!(plan_run(&[], &basic, 2, cw), vec![PlanCell::Plain; 2]);
        assert_eq!(plan_run(&[info(0, 2, cw, 5)], &basic, 2, 0.0), vec![PlanCell::Plain; 2]);
    }

    const DEFAULT_FAMILY: &str = "JetBrainsMono Nerd Font Mono";
    const SIZE: f32 = 16.0;

    fn font_system_with_default_font() -> Option<glyphon::FontSystem> {
        let font_system = glyphon::FontSystem::new();
        let present = font_system
            .db()
            .faces()
            .any(|face| face.families.iter().any(|(name, _)| name == DEFAULT_FAMILY));
        present.then_some(font_system)
    }

    fn rendered(
        font_system: &mut glyphon::FontSystem,
        row: &[Cell],
        ligatures: bool,
        cursor: Option<usize>,
    ) -> (Vec<(i32, i32, Vec<u8>)>, usize) {
        let (cell_width, cell_height) = Renderer::measure_cell_size(DEFAULT_FAMILY, SIZE);
        let metrics = glyphon::Metrics::new(SIZE, cell_height);
        let baseline = Renderer::measure_baseline(DEFAULT_FAMILY, font_system, metrics);
        let attrs = glyphon::Attrs::new().family(Renderer::resolve_family(DEFAULT_FAMILY));
        let mut swash_cache = glyphon::SwashCache::new();
        let mut glyph_cache = GlyphCache::default();
        let style = crate::RowStyle { ligatures, ..crate::RowStyle::default() };
        let out = Renderer::build_row_styled(
            &mut glyph_cache,
            font_system,
            &mut swash_cache,
            metrics,
            &attrs,
            row,
            0,
            row.len(),
            cell_width,
            cell_height,
            baseline,
            monkeyshell_vt::Rgb { r: 0, g: 0, b: 0 },
            1.0,
            false,
            2000.0,
            400.0,
            cursor.map(|col| (col, monkeyshell_vt::CursorShape::Block)),
            0.0,
            0.0,
            &style,
        );
        let glyphs = out
            .glyphs
            .iter()
            .map(|g| {
                let entry = glyph_cache.entries[g.id as usize].as_ref().unwrap();
                ((g.left * 100.0) as i32, (g.top * 100.0) as i32, entry.data.clone())
            })
            .collect();
        (glyphs, out.bg.len())
    }

    #[test]
    fn the_default_font_declares_the_calt_feature() {
        let Some(font_system) = font_system_with_default_font() else { return };
        let face_id = font_system
            .db()
            .faces()
            .find(|face| face.families.iter().any(|(name, _)| name == DEFAULT_FAMILY) && face.weight == glyphon::fontdb::Weight::NORMAL)
            .map(|face| face.id)
            .unwrap();
        let has_calt = font_system
            .db()
            .with_face_data(face_id, |data, index| {
                let face = ttf_parser::Face::parse(data, index).unwrap();
                face.tables().gsub.is_some_and(|gsub| {
                    (0..gsub.features.len()).filter_map(|i| gsub.features.get(i)).any(|f| f.tag.to_bytes() == *b"calt")
                })
            })
            .unwrap();
        assert!(has_calt);
    }

    #[test]
    fn arrows_and_comparisons_ligate_on_the_grid_with_the_default_font() {
        let Some(mut font_system) = font_system_with_default_font() else { return };
        let (cell_width, cell_height) = Renderer::measure_cell_size(DEFAULT_FAMILY, SIZE);
        let metrics = glyphon::Metrics::new(SIZE, cell_height);
        let attrs = glyphon::Attrs::new().family(Renderer::resolve_family(DEFAULT_FAMILY));
        for text in ["->", "=>", "!=", "==", ">=", "<=", "===", "!==", "::"] {
            let plan = Renderer::shape_ligature_run(&mut font_system, metrics, &attrs, text, cell_width);
            assert_eq!(plan.len(), text.chars().count());
            assert!(plan.iter().any(|cell| *cell != LigatureCell::Plain), "{text} did not ligate");
        }
        let plain = Renderer::shape_ligature_run(&mut font_system, metrics, &attrs, "ab", cell_width);
        assert!(plain.iter().all(|cell| *cell == LigatureCell::Plain));
    }

    #[test]
    fn enabling_ligatures_changes_the_pixels_of_an_arrow_and_disabling_restores_them() {
        let Some(mut font_system) = font_system_with_default_font() else { return };
        let row = cells("a->b");
        let off = rendered(&mut font_system, &row, false, None);
        let on = rendered(&mut font_system, &row, true, None);
        assert_eq!(off.0.len(), on.0.len());
        assert_ne!(off.0, on.0);
        assert_eq!(off, rendered(&mut font_system, &row, false, None));
    }

    #[test]
    fn plain_text_is_identical_with_ligatures_on_or_off() {
        let Some(mut font_system) = font_system_with_default_font() else { return };
        let row = cells("hello world 123");
        assert_eq!(rendered(&mut font_system, &row, false, None), rendered(&mut font_system, &row, true, None));
    }

    #[test]
    fn the_cursor_on_a_ligature_draws_it_cell_by_cell() {
        let Some(mut font_system) = font_system_with_default_font() else { return };
        let row = cells("a->b");
        let off = rendered(&mut font_system, &row, false, Some(2));
        let on = rendered(&mut font_system, &row, true, Some(2));
        assert_eq!(off, on);
    }

    #[test]
    fn a_row_with_wide_characters_is_not_shaped() {
        let Some(mut font_system) = font_system_with_default_font() else { return };
        let mut row = cells("a->b");
        row.push(Cell { c: '\u{4e2d}', ..Cell::default() });
        row.push(Cell { c: ' ', wide_spacer: true, ..Cell::default() });
        assert_eq!(rendered(&mut font_system, &row, false, None), rendered(&mut font_system, &row, true, None));
    }

    #[test]
    fn box_drawing_cells_keep_their_procedural_quads() {
        let Some(mut font_system) = font_system_with_default_font() else { return };
        let row = cells("\u{2500}\u{2500}->\u{2502}");
        let off = rendered(&mut font_system, &row, false, None);
        let on = rendered(&mut font_system, &row, true, None);
        assert_eq!(off.1, on.1);
    }

    #[test]
    fn the_shaped_run_cache_is_reused_and_bounded() {
        let Some(mut font_system) = font_system_with_default_font() else { return };
        let (cell_width, cell_height) = Renderer::measure_cell_size(DEFAULT_FAMILY, SIZE);
        let metrics = glyphon::Metrics::new(SIZE, cell_height);
        let attrs = glyphon::Attrs::new().family(Renderer::resolve_family(DEFAULT_FAMILY));
        let mut glyph_cache = GlyphCache::default();
        let row = cells("->");
        let first = Renderer::plan_row_ligatures(&mut glyph_cache, &mut font_system, metrics, &attrs, &row, cell_width, cell_height, None);
        assert_eq!(glyph_cache.shaped_run_count, 1);
        let second = Renderer::plan_row_ligatures(&mut glyph_cache, &mut font_system, metrics, &attrs, &row, cell_width, cell_height, None);
        assert_eq!(glyph_cache.shaped_run_count, 1);
        assert_eq!(first, second);
        glyph_cache.shaped_run_count = SHAPED_RUN_CACHE_CAPACITY;
        Renderer::plan_row_ligatures(&mut glyph_cache, &mut font_system, metrics, &attrs, &cells("=>"), cell_width, cell_height, None);
        assert_eq!(glyph_cache.shaped_run_count, 1);
        assert_eq!(glyph_cache.shaped_runs.values().map(|runs| runs.len()).sum::<usize>(), 1);
    }
}
