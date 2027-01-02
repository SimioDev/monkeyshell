use super::*;
use crate::key_input::{KeyInput, command_key_modifiers};
use monkeyshell_platform::Os;

impl ApplicationHandler<crate::wake::AppEvent> for App {
    fn user_event(&mut self, _event_loop: &ActiveEventLoop, _event: crate::wake::AppEvent) {}

    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.window.is_some() {
            return;
        }

        let window_attrs = Window::default_attributes()
            .with_title(self.window_plan.title.as_deref().unwrap_or(DEFAULT_WINDOW_TITLE))
            .with_maximized(self.window_plan.maximize)
            .with_fullscreen(self.window_plan.fullscreen_mode())
            .with_decorations(!self.window_plan.borderless)
            .with_transparent(true)
            .with_window_icon(app_icon());
        #[cfg(target_os = "linux")]
        let window_attrs = window_attrs.with_name("monkeyshell", "monkeyshell");
        let window = event_loop
            .create_window(window_attrs)
            .expect("failed to create window");

        self.scale_factor = window.scale_factor();
        self.cell_size = Renderer::measure_cell_size(
            &self.config.font_family,
            Renderer::physical_font_size(self.config.font_size, self.scale_factor),
        );
        self.chrome_cell_size = Renderer::measure_cell_size(
            &self.config.font_family,
            Renderer::physical_font_size(self.chrome_font_size, self.scale_factor),
        );
        for pane in self.panes.values_mut() {
            pane.font_size = self.config.font_size;
            pane.cell_size = self.cell_size;
        }

        if let Some(size) = crate::window_options::startup_size(
            &self.window_plan,
            self.cell_size,
            self.chrome_cell_size.1,
            self.scale_factor,
        ) {
            let _ = window.request_inner_size(size);
        }
        let size = window.inner_size();
        self.handle_resize(size.width, size.height);

        // `Renderer` borrows the window for its wgpu surface. This process
        // creates exactly one window and keeps it for the whole program
        // lifetime (it exits via `event_loop.exit()`, never by dropping
        // the window early), so leaking it into a `&'static Window` is a
        // bounded, one-time trade: it turns the self-referential
        // Window+Renderer pair into two plain fields instead of needing
        // `Pin`/unsafe self-reference plumbing, at the cost of never
        // freeing this one allocation (reclaimed by the OS on exit anyway).
        let window: &'static Window = Box::leak(Box::new(window));

        match Renderer::new(window, &self.config, self.scale_factor) {
            Ok(renderer) => {
                self.renderer = Some(renderer);
                self.window = Some(window);
            }
            Err(err) => {
                eprintln!("monkeyshell: could not start the GPU renderer: {err}");
                eprintln!(
                    "monkeyshell: this usually means no compatible GPU/Vulkan driver was found."
                );
                event_loop.exit();
            }
        }
    }

    fn window_event(&mut self, _event_loop: &ActiveEventLoop, _id: WindowId, event: WindowEvent) {
        self.handle_window_event(event);
    }

    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        self.drain_control_requests();
        self.tick_mcp(Instant::now());
        self.drain_single_instance();
        self.tick_config_reload(Instant::now());
        let image_pasted = self.poll_image_paste();
        self.tick_image_cleanup(Instant::now());
        self.flush_dropped_files();
        self.expire_ui_waiters(Instant::now());
        if self.quit_requested {
            self.save_session_on_exit();
            event_loop.exit();
            return;
        }
        self.tick_session_save(Instant::now());
        self.tick_update_check(Instant::now());
        // Pump the PTY even when no window event arrived this tick, so
        // shell output shows up continuously rather than only on input.
        let pty_dirty = self.pump_pty();
        if let Some(watch) = self.pty_watch.as_ref() {
            watch.drained();
        }
        self.reap_exited_panes();
        self.sync_pty_watch();
        self.broadcast_control_events();
        if self.tabs.is_empty() {
            event_loop.exit();
            return;
        }
        if let Some((x, y)) = self.touch_tracker.take_long_press(Instant::now())
            && let Some(device_id) = self.touch_device_id
        {
            self.mouse_pos = (x, y);
            if self.touch_pressed {
                self.touch_pressed = false;
                self.handle_window_event(WindowEvent::MouseInput {
                    device_id,
                    state: ElementState::Released,
                    button: MouseButton::Left,
                });
            }
            for state in [ElementState::Pressed, ElementState::Released] {
                self.handle_window_event(WindowEvent::MouseInput {
                    device_id,
                    state,
                    button: MouseButton::Right,
                });
            }
        }
        let autoscrolled = self.tick_selection_autoscroll();
        let (scrollbar_dirty, scrollbar_wake) = self.tick_scrollbars(Instant::now());
        let resize_dirty = std::mem::take(&mut self.resize_dirty);
        let scroll_dirty = std::mem::take(&mut self.scroll_dirty) || scrollbar_dirty;
        let selection_dirty = std::mem::take(&mut self.selection_dirty) || autoscrolled;
        let context_menu_dirty = std::mem::take(&mut self.context_menu_dirty);
        let preferences_dirty = std::mem::take(&mut self.preferences_dirty);
        let search_dirty = std::mem::take(&mut self.search_dirty);
        let tab_rename_dirty = std::mem::take(&mut self.tab_rename_dirty);
        let pending_close_dirty = std::mem::take(&mut self.pending_close_dirty);
        let mcp_dirty = std::mem::take(&mut self.mcp.dirty);
        let changes_polled = self.poll_changes();
        let changes_dirty = std::mem::take(&mut self.changes_dirty) || changes_polled;
        let branch_polled = self.branch_cache.poll(Instant::now());
        let agents_ticked = self.tick_agents(Instant::now());
        let agents_dirty = std::mem::take(&mut self.agents_dirty) || agents_ticked;
        let completion_dirty = self.completion_tick(Instant::now());
        let assistant_polled = self.poll_assistant();
        let assistant_dirty = std::mem::take(&mut self.assistant_dirty) || assistant_polled;
        let layout_dirty = std::mem::take(&mut self.layout_dirty);
        let toasts_active = self.toasts_active();
        let now = Instant::now();
        let bell_flash_pending = self
            .panes
            .values()
            .any(|pane| pane.bell_flash_started.is_some_and(|started| bell_flash_active(started, now)));
        let active_now = pty_dirty
            || resize_dirty
            || scroll_dirty
            || selection_dirty
            || context_menu_dirty
            || preferences_dirty
            || search_dirty
            || tab_rename_dirty
            || pending_close_dirty
            || mcp_dirty
            || assistant_dirty
            || changes_dirty
            || agents_dirty
            || branch_polled
            || layout_dirty
            || toasts_active
            || image_pasted
            || completion_dirty
            || self.completion_popup_open()
            || bell_flash_pending;
        if active_now
            && let Some(window) = self.window.as_ref()
        {
            window.request_redraw();
        }
        let blink_interval = Duration::from_millis(self.config.appearance.cursor.blink_interval_ms as u64);
        let blink_now = Instant::now();
        let blink_active = self.focused_cursor_blinks();
        if active_now {
            self.last_activity = Instant::now();
        }
        let mut wake = crate::wake::poll_interval(self.relaxed_wait_allowed(), self.last_activity.elapsed());
        if self.cursor_blink.tick(blink_active, blink_now, blink_interval)
            && let Some(window) = self.window.as_ref()
        {
            window.request_redraw();
        }
        if blink_active {
            wake = wake.min(self.cursor_blink.next_wake(blink_now, blink_interval));
        }
        if let Some(next) = scrollbar_wake {
            wake = wake.min(next);
        }
        event_loop.set_control_flow(ControlFlow::WaitUntil(Instant::now() + wake));
    }
}

impl App {
    pub(crate) fn handle_window_event(&mut self, event: WindowEvent) {
        if self.completion_popup_open()
            && matches!(
                event,
                WindowEvent::MouseInput { state: ElementState::Pressed, .. }
                    | WindowEvent::Resized(_)
                    | WindowEvent::Focused(false)
            )
        {
            self.close_completion();
        }
        if (self.divider_drag.is_some() || self.title_drag.is_some())
            && (matches!(event, WindowEvent::Focused(false)) || self.palette_open || self.another_modal_is_open())
        {
            self.cancel_pointer_drags();
        }
        if self.mcp_prompt_open() {
            if let Some(window) = self.window
                && let Some(renderer) = self.renderer.as_mut()
            {
                renderer.egui_on_window_event(window, &event);
            }
            self.mcp.dirty = true;
            match event {
                WindowEvent::CloseRequested
                | WindowEvent::Resized(_)
                | WindowEvent::RedrawRequested
                | WindowEvent::ScaleFactorChanged { .. }
                | WindowEvent::ModifiersChanged(_)
                | WindowEvent::Focused(_) => {}
                _ => return,
            }
        }
        if self.preferences_open {
            let mut consumed = false;
            if let Some(window) = self.window
                && let Some(renderer) = self.renderer.as_mut()
            {
                consumed = renderer.egui_on_window_event(window, &event);
            }
            self.preferences_dirty = true;
            if !consumed && matches!(event, WindowEvent::MouseInput { state: ElementState::Pressed, .. }) {
                self.close_preferences();
            }
            if let WindowEvent::DroppedFile(path) = &event {
                self.handle_dropped_file(path.clone());
                return;
            }
            match event {
                WindowEvent::CloseRequested
                | WindowEvent::Resized(_)
                | WindowEvent::RedrawRequested
                | WindowEvent::ScaleFactorChanged { .. }
                | WindowEvent::ModifiersChanged(_)
                | WindowEvent::Focused(_) => {}
                _ => return,
            }
        }
        if self.search_open {
            if let Some(window) = self.window
                && let Some(renderer) = self.renderer.as_mut()
            {
                renderer.egui_on_window_event(window, &event);
            }
            self.search_dirty = true;
            match event {
                WindowEvent::CloseRequested
                | WindowEvent::Resized(_)
                | WindowEvent::RedrawRequested
                | WindowEvent::ScaleFactorChanged { .. }
                | WindowEvent::ModifiersChanged(_)
                | WindowEvent::Focused(_) => {}
                _ => return,
            }
        }
        if self.changes_open {
            if let Some(window) = self.window
                && let Some(renderer) = self.renderer.as_mut()
            {
                renderer.egui_on_window_event(window, &event);
            }
            self.changes_dirty = true;
            match event {
                WindowEvent::CloseRequested
                | WindowEvent::Resized(_)
                | WindowEvent::RedrawRequested
                | WindowEvent::ScaleFactorChanged { .. }
                | WindowEvent::ModifiersChanged(_)
                | WindowEvent::Focused(_) => {}
                _ => return,
            }
        }
        if self.agents_open {
            if let Some(window) = self.window
                && let Some(renderer) = self.renderer.as_mut()
            {
                renderer.egui_on_window_event(window, &event);
            }
            self.agents_dirty = true;
            match event {
                WindowEvent::CloseRequested
                | WindowEvent::Resized(_)
                | WindowEvent::RedrawRequested
                | WindowEvent::ScaleFactorChanged { .. }
                | WindowEvent::ModifiersChanged(_)
                | WindowEvent::Focused(_) => {}
                _ => return,
            }
        }
        if self.palette_open {
            if let Some(window) = self.window
                && let Some(renderer) = self.renderer.as_mut()
            {
                renderer.egui_on_window_event(window, &event);
            }
            self.palette_dirty = true;
            match event {
                WindowEvent::CloseRequested
                | WindowEvent::Resized(_)
                | WindowEvent::RedrawRequested
                | WindowEvent::ScaleFactorChanged { .. }
                | WindowEvent::ModifiersChanged(_)
                | WindowEvent::Focused(_) => {}
                _ => return,
            }
        }
        if self.pending_close.is_some() {
            if let Some(window) = self.window
                && let Some(renderer) = self.renderer.as_mut()
            {
                renderer.egui_on_window_event(window, &event);
            }
            self.pending_close_dirty = true;
            match event {
                WindowEvent::CloseRequested
                | WindowEvent::Resized(_)
                | WindowEvent::RedrawRequested
                | WindowEvent::ScaleFactorChanged { .. }
                | WindowEvent::ModifiersChanged(_)
                | WindowEvent::Focused(_) => {}
                _ => return,
            }
        }
        if self.assistant_open {
            let mut consumed = false;
            if let Some(window) = self.window
                && let Some(renderer) = self.renderer.as_mut()
            {
                consumed = renderer.egui_on_window_event(window, &event);
            }
            self.assistant_dirty = true;
            if let WindowEvent::KeyboardInput { event: key_event, .. } = &event
                && key_event.state == ElementState::Pressed
            {
                if self.assistant_compose_key(&key_event.logical_key) {
                    return;
                }
                if matches!(key_event.logical_key, Key::Named(NamedKey::Escape)) {
                    self.close_assistant_panel();
                    return;
                }
            }
            if consumed || (self.assistant_compose.is_some() && matches!(event, WindowEvent::KeyboardInput { .. })) {
                return;
            }
        }
        if self.tab_rename_open {
            if let Some(window) = self.window
                && let Some(renderer) = self.renderer.as_mut()
            {
                renderer.egui_on_window_event(window, &event);
            }
            self.tab_rename_dirty = true;
            match event {
                WindowEvent::CloseRequested
                | WindowEvent::Resized(_)
                | WindowEvent::RedrawRequested
                | WindowEvent::ScaleFactorChanged { .. }
                | WindowEvent::ModifiersChanged(_)
                | WindowEvent::Focused(_) => {}
                _ => return,
            }
        }
        if self.toasts_active()
            && matches!(
                event,
                WindowEvent::CursorMoved { .. } | WindowEvent::CursorLeft { .. } | WindowEvent::MouseInput { .. }
            )
        {
            if let Some(window) = self.window
                && let Some(renderer) = self.renderer.as_mut()
            {
                renderer.egui_on_window_event(window, &event);
            }
            if matches!(event, WindowEvent::MouseInput { .. }) && self.pointer_over_toast() {
                return;
            }
        }
        match event {
            WindowEvent::CloseRequested => self.request_quit(),
            WindowEvent::DroppedFile(path) => self.handle_dropped_file(path),
            WindowEvent::Resized(size) => self.handle_resized_event(size),
            WindowEvent::RedrawRequested => {
                self.redraw();
                if let Some(action) = self.palette_pending_action.take() {
                    self.perform_key_action(action);
                }
            }
            WindowEvent::ModifiersChanged(modifiers) => {
                self.modifiers = modifiers.state();
                let (x, y) = self.mouse_pos;
                self.update_hovered_url(x, y);
            }
            WindowEvent::ScaleFactorChanged { scale_factor, .. } => {
                self.scale_factor = scale_factor;
                if let Some(renderer) = self.renderer.as_mut() {
                    renderer.set_scale_factor(self.scale_factor);
                }
                self.cell_size = Renderer::measure_cell_size(
                    &self.config.font_family,
                    Renderer::physical_font_size(self.config.font_size, self.scale_factor),
                );
                self.chrome_cell_size = Renderer::measure_cell_size(
                    &self.config.font_family,
                    Renderer::physical_font_size(self.chrome_font_size, self.scale_factor),
                );
                if let Some(window) = self.window.as_ref() {
                    let size = window.inner_size();
                    self.handle_resize(size.width, size.height);
                }
            }
            WindowEvent::Ime(ime) => self.handle_ime_event(&ime),
            WindowEvent::Focused(focused) => {
                self.window_focused = focused;
                self.ime_allowed_applied = None;
                if !focused {
                    self.ime.reset();
                }
                self.cursor_blink.reset(Instant::now());
                if let Some(pane_id) = self.tabs.get(self.active_tab).map(|tab| tab.focused)
                    && let Some(pane) = self.panes.get_mut(&pane_id)
                    && pane.vt.focus_reporting_active()
                {
                    let bytes: &[u8] = if focused { b"\x1b[I" } else { b"\x1b[O" };
                    pane.queue_write(bytes);
                }
                if let Some(window) = self.window.as_ref() {
                    window.request_redraw();
                }
            }
            WindowEvent::MouseWheel { delta, .. } => {
                let (x, y) = self.mouse_pos;
                let Some(pane_id) = self.pane_id_under_or_focused(x, y) else {
                    return;
                };
                if self.modifiers.control_key() {
                    self.zoom_pane_font_with_wheel(pane_id, delta);
                    return;
                }
                let content_origin = self.window.as_ref().and_then(|w| {
                    let size = w.inner_size();
                    self.pane_content_origin(pane_id, size.width as f32, size.height as f32)
                });
                let modifiers = self.modifiers;
                let Some(pane) = self.panes.get_mut(&pane_id) else {
                    return;
                };
                let cell_size = pane.cell_size;
                let lines = accumulate_scroll_lines(&mut pane.scroll_accumulator, delta, cell_size.1);
                if lines == 0 {
                    return;
                }
                if !modifiers.shift_key()
                    && pane.vt.mouse_reporting_active()
                    && let Some((origin_x, origin_y)) = content_origin
                {
                    let (row, col, _) =
                        pixel_to_cell(x - origin_x, y - origin_y, cell_size, pane.rows, pane.cols);
                    if let Some(bytes) =
                        wheel_report_bytes(pane.vt.sgr_mouse_mode_active(), lines > 0, col, row, modifiers)
                    {
                        for _ in 0..lines.unsigned_abs() {
                            pane.queue_write(&bytes);
                        }
                    }
                    return;
                }
                if pane.vt.alt_screen_active() {
                    let bytes: &[u8] = if lines > 0 { b"\x1b[A" } else { b"\x1b[B" };
                    for _ in 0..lines.unsigned_abs() {
                        pane.queue_write(bytes);
                    }
                } else {
                    pane.vt.scroll(Scroll::Delta(lines));
                    self.scroll_dirty = true;
                }
            }
            WindowEvent::CursorLeft { .. } => {
                self.scrollbar_clear_hover();
                if self.tab_hover != monkeyshell_renderer::TabHover::None || self.title_hover.is_some() {
                    self.tab_hover = monkeyshell_renderer::TabHover::None;
                    self.title_hover = None;
                    self.context_menu_dirty = true;
                }
            }
            WindowEvent::CursorMoved { position, .. } => {
                self.mouse_pos = (position.x, position.y);
                if self.scrollbar_motion(position.x, position.y) {
                    return;
                }
                self.update_hovered_url(position.x, position.y);
                self.update_divider_cursor(position.x, position.y);
                self.update_chrome_hover(position.x, position.y);
                if let Some(size) = self.window.as_ref().map(|w| w.inner_size()) {
                    self.sloppy_focus_at_with_size(position.x, position.y, size.width as f32, size.height as f32);
                }
                if self.divider_drag.is_some() {
                    self.drag_divider(position.x, position.y);
                } else if let Some(dragging_index) = self.dragging_tab {
                    self.handle_tab_drag(dragging_index, position.x, position.y);
                } else if let Some(menu) = self.context_menu.as_mut() {
                    let hovered = context_menu_hit_test(
                        menu.x,
                        menu.y,
                        menu.item_width,
                        menu.item_height,
                        menu.actions.len(),
                        position.x,
                        position.y,
                    );
                    if hovered != menu.hovered {
                        menu.hovered = hovered;
                        self.context_menu_dirty = true;
                    }
                } else if let Some(window_size) = self.window.as_ref().map(|w| w.inner_size())
                    && let Some(pane_id) = self.tabs.get(self.active_tab).map(|tab| tab.focused)
                    && let Some((origin_x, origin_y)) =
                        self.pane_content_origin(pane_id, window_size.width as f32, window_size.height as f32)
                    && let Some(pane) = self.panes.get_mut(&pane_id)
                    && (pane.mouse_button_down
                        || pane.reporting_mouse_button.is_some()
                        || pane.vt.mouse_any_motion_active())
                {
                    let (row, col, edge) = pixel_to_cell(
                        position.x - origin_x,
                        position.y - origin_y,
                        pane.cell_size,
                        pane.rows,
                        pane.cols,
                    );
                    let motion_button = pane
                        .reporting_mouse_button
                        .filter(|_| pane.vt.mouse_drag_reporting_active())
                        .or_else(|| pane.vt.mouse_any_motion_active().then_some(3));
                    if let Some(button_code) = motion_button {
                        if pane.last_reported_mouse_cell != Some((row, col)) {
                            pane.last_reported_mouse_cell = Some((row, col));
                            if let Some(bytes) = mouse_report_bytes(
                                pane.vt.sgr_mouse_mode_active(),
                                button_code,
                                MouseReportKind::Motion,
                                col,
                                row,
                                self.modifiers,
                            ) {
                                pane.queue_write(&bytes);
                            }
                        }
                    } else if pane.mouse_button_down {
                        pane.vt.update_selection(row, col, edge);
                        self.selection_dirty = true;
                    }
                }
            }
            WindowEvent::MouseInput { state, button, .. } => {
                let (x, y) = self.mouse_pos;
                let over_chrome =
                    self.context_menu.is_some() || y < tab_bar_height(self.chrome_cell_size.1) as f64;
                if button == MouseButton::Left {
                    if state == ElementState::Released && self.scrollbar_release() {
                        return;
                    }
                    if state == ElementState::Released && self.finish_title_drag(x, y) {
                        return;
                    }
                    if state == ElementState::Pressed
                        && !over_chrome
                        && let Some(hit) = self.pane_title_hit(x, y)
                    {
                        self.press_pane_title(hit);
                        return;
                    }
                    if state == ElementState::Released && self.end_divider_drag() {
                        return;
                    }
                    if state == ElementState::Pressed && !over_chrome && self.begin_divider_drag(x, y) {
                        return;
                    }
                    if state == ElementState::Pressed
                        && !over_chrome
                        && !self.modifiers.shift_key()
                        && !self.modifiers.control_key()
                        && self.scrollbar_press(x, y)
                    {
                        return;
                    }
                }
                if !over_chrome {
                    let pressed = state == ElementState::Pressed;
                    if pressed {
                        self.focus_pane_at(x, y);
                    }
                    if !self.modifiers.shift_key()
                        && !self.modifiers.control_key()
                        && let Some(button_code) = mouse_report_button_code(button)
                        && let Some(pane_id) = if pressed {
                            self.tabs.get(self.active_tab).map(|tab| tab.focused)
                        } else {
                            self.pane_with_mouse_button_held(button_code)
                                .or_else(|| self.tabs.get(self.active_tab).map(|tab| tab.focused))
                        }
                        && self.send_mouse_button_report(pane_id, button_code, pressed)
                    {
                        return;
                    }
                }
                match button {
                MouseButton::Left => {
                    if state == ElementState::Released {
                        self.dragging_tab = None;
                    }
                    if self.context_menu.is_some() {
                        if state == ElementState::Pressed {
                            let (x, y) = self.mouse_pos;
                            self.handle_context_menu_click(x, y);
                        }
                        return;
                    }
                    let (x, y) = self.mouse_pos;
                    if state == ElementState::Pressed && y < tab_bar_height(self.chrome_cell_size.1) as f64 {
                        self.handle_tab_bar_click(x, y);
                        return;
                    }
                    let Some(window_size) = self.window.as_ref().map(|w| w.inner_size()) else {
                        return;
                    };
                    let Some(pane_id) = (if state == ElementState::Pressed {
                        self.tabs.get(self.active_tab).map(|tab| tab.focused)
                    } else {
                        self.pane_with_local_selection_held()
                            .or_else(|| self.tabs.get(self.active_tab).map(|tab| tab.focused))
                    }) else {
                        return;
                    };
                    let Some((origin_x, origin_y)) =
                        self.pane_content_origin(pane_id, window_size.width as f32, window_size.height as f32)
                    else {
                        return;
                    };
                    let Some(pane) = self.panes.get_mut(&pane_id) else {
                        return;
                    };
                    match state {
                        ElementState::Pressed => {
                            let (row, col, edge) = pixel_to_cell(
                                x - origin_x,
                                y - origin_y,
                                pane.cell_size,
                                pane.rows,
                                pane.cols,
                            );
                            if self.modifiers.control_key() {
                                if let Some(url) =
                                    ctrl_click_url_to_open(self.config.features.clickable_urls, pane.vt.url_at(row, col))
                                {
                                    open_url_in_browser(&url);
                                }
                                return;
                            }
                            if self.modifiers.shift_key() && pane.vt.has_selection() {
                                pane.vt.update_selection(row, col, edge);
                            } else {
                                let now = Instant::now();
                                let count = next_click_count(pane.last_click, now, x, y);
                                pane.last_click = Some((now, x, y, count));
                                let kind = selection_kind_for_click(count, self.modifiers.alt_key());
                                pane.vt.start_selection(kind, row, col, edge);
                            }
                            pane.mouse_button_down = true;
                            self.selection_dirty = true;
                        }
                        ElementState::Released => {
                            if !pane.mouse_button_down {
                                return;
                            }
                            pane.mouse_button_down = false;
                            match pane.vt.selected_text() {
                                Some(text) if !text.is_empty() => {
                                    let targets = crate::terminal_behavior::selection_copy_targets(&self.config.terminal);
                                    if targets.clipboard {
                                        copy_to_clipboard(&mut self.clipboard, &text);
                                    }
                                    if targets.primary {
                                        copy_to_primary(&mut self.clipboard, &text);
                                    }
                                }
                                _ => pane.vt.clear_selection(),
                            }
                            self.selection_dirty = true;
                        }
                    }
                }
                MouseButton::Middle if state == ElementState::Pressed => {
                    if self.mouse_pos.1 < tab_bar_height(self.chrome_cell_size.1) as f64 {
                        let (x, y) = self.mouse_pos;
                        self.close_tab_at(x, y);
                        return;
                    }
                    if crate::terminal_behavior::middle_click_pastes(&self.config.terminal) {
                        self.paste_primary_into_focused();
                    }
                }
                MouseButton::Right if state == ElementState::Pressed => {
                    if self.mouse_pos.1 < tab_bar_height(self.chrome_cell_size.1) as f64 {
                        let (x, y) = self.mouse_pos;
                        self.open_tab_context_menu_at(x, y);
                        return;
                    }
                    let Some(pane_id) = self.tabs.get(self.active_tab).map(|tab| tab.focused) else {
                        return;
                    };
                    let Some(pane) = self.panes.get_mut(&pane_id) else {
                        return;
                    };
                    if pane.mouse_button_down {
                        pane.mouse_button_down = false;
                        pane.vt.clear_selection();
                        pane.last_click = None;
                        self.selection_dirty = true;
                    }
                    let has_selection = pane.vt.has_selection();
                    let (x, y) = self.mouse_pos;
                    let (window_width, window_height) = self
                        .window
                        .as_ref()
                        .map(|window| {
                            let size = window.inner_size();
                            (size.width as f32, size.height as f32)
                        })
                        .unwrap_or((f32::MAX, f32::MAX));
                    open_or_reposition_context_menu(
                        &mut self.context_menu,
                        x,
                        y,
                        has_selection,
                        self.config.assistant.enabled,
                        self.chrome_cell_size.0,
                        self.chrome_cell_size.1,
                        window_width,
                        window_height,
                    );
                    if let Some(link) = self.link_at(x, y)
                        && let Some(menu) = self.context_menu.as_mut()
                    {
                        attach_link_to_menu(
                            menu,
                            link,
                            x,
                            y,
                            self.chrome_cell_size.0,
                            self.chrome_cell_size.1,
                            window_width,
                            window_height,
                        );
                    }
                    let plugin_entries = self.plugin_menu_entries();
                    if let Some(menu) = self.context_menu.as_mut() {
                        attach_plugin_actions(
                            menu,
                            plugin_entries,
                            x,
                            y,
                            self.chrome_cell_size.0,
                            self.chrome_cell_size.1,
                            window_width,
                            window_height,
                        );
                    }
                    let ssh_actions = self.pane_ssh_menu_actions(pane_id);
                    if let Some(menu) = self.context_menu.as_mut() {
                        attach_ssh_actions(
                            menu,
                            ssh_actions,
                            x,
                            y,
                            self.chrome_cell_size.0,
                            self.chrome_cell_size.1,
                            window_width,
                            window_height,
                        );
                    }
                    self.context_menu_dirty = true;
                }
                _ => {}
                }
            }
            WindowEvent::Touch(touch) => {
                self.mouse_pos = (touch.location.x, touch.location.y);
                self.touch_device_id = Some(touch.device_id);
                let device_id = touch.device_id;
                match touch.phase {
                    TouchPhase::Started => {
                        self.touch_tracker.begin(touch.id, (touch.location.x, touch.location.y), Instant::now());
                        if self.touch_tracker.finger_count() >= 2 {
                            if self.touch_pressed {
                                self.touch_pressed = false;
                                self.handle_window_event(WindowEvent::MouseInput {
                                        device_id,
                                        state: ElementState::Released,
                                        button: MouseButton::Left,
                                    },
                                );
                            }
                            self.touch_scrolling = true;
                        } else {
                            self.touch_pressed = true;
                            self.handle_window_event(WindowEvent::MouseInput {
                                    device_id,
                                    state: ElementState::Pressed,
                                    button: MouseButton::Left,
                                },
                            );
                        }
                    }
                    TouchPhase::Moved => {
                        let dy = self.touch_tracker.moved(touch.id, (touch.location.x, touch.location.y));
                        if self.touch_scrolling {
                            let pinch = self.touch_tracker.pinch_distance_delta();
                            if pinch.abs() >= 1.0 && pinch.abs() > dy.abs() * 1.5 {
                                if let Some(midpoint) = self.touch_tracker.midpoint() {
                                    self.apply_pinch(pinch, midpoint);
                                }
                            } else if dy != 0.0 {
                                self.handle_window_event(WindowEvent::MouseWheel {
                                        device_id,
                                        delta: MouseScrollDelta::PixelDelta(winit::dpi::PhysicalPosition::new(0.0, dy)),
                                        phase: TouchPhase::Moved,
                                    },
                                );
                            }
                        } else if self.touch_pressed {
                            self.handle_window_event(WindowEvent::CursorMoved { device_id, position: touch.location },
                            );
                        }
                    }
                    TouchPhase::Ended | TouchPhase::Cancelled => {
                        self.touch_tracker.end(touch.id);
                        if self.touch_tracker.finger_count() == 0 {
                            self.touch_scrolling = false;
                            self.touch_pinch_accumulator = 0.0;
                        }
                        if self.touch_pressed {
                            self.touch_pressed = false;
                            self.handle_window_event(WindowEvent::MouseInput {
                                    device_id,
                                    state: ElementState::Released,
                                    button: MouseButton::Left,
                                },
                            );
                        }
                    }
                }
            }
            WindowEvent::KeyboardInput { event, .. } => {
                self.handle_key_input(KeyInput::from(&event));
            }
            _ => {}
        }
    }

    pub(crate) fn handle_key_input(&mut self, event: KeyInput) {
        let saved = self.modifiers;
        self.modifiers = crate::key_input::effective_modifiers(saved, event.text.as_deref(), Os::current());
        self.handle_key_input_inner(event);
        self.modifiers = saved;
    }

    fn handle_key_input_inner(&mut self, event: KeyInput) {
                if event.state != ElementState::Pressed {
                    self.handle_key_release(&event);
                    return;
                }
                self.cursor_blink.reset(Instant::now());
                if self.context_menu.is_some() {
                    if let Key::Named(NamedKey::Escape) = event.logical_key {
                        self.context_menu = None;
                        self.context_menu_dirty = true;
                    }
                    return;
                }
                let Some(pane_id) = self.tabs.get(self.active_tab).map(|tab| tab.focused) else {
                    return;
                };
                if let Some(modifiers) = command_key_modifiers(self.modifiers, &event.logical_key, Os::current()) {
                    if let Some(combo) = key_combo_from_event(modifiers, &event.logical_key)
                        && let Some(action) = self.config.keybindings.action_for(&combo)
                    {
                        self.perform_key_action(action);
                    }
                    return;
                }
                if self.completion_handle_key(pane_id, &event) {
                    return;
                }
                if let Some(combo) = key_combo_from_event(self.modifiers, &event.logical_key)
                    && let Some(action) = self.config.keybindings.action_for(&combo)
                {
                    self.perform_key_action(action);
                    return;
                }
                if self.handle_plugin_shortcut(&event.logical_key) {
                    return;
                }
                if self.panes.get(&pane_id).is_some_and(|pane| pane.is_held()) {
                    if event.logical_key == Key::Named(NamedKey::Enter) {
                        self.close_focused_pane();
                    }
                    return;
                }
                let Some(pane) = self.panes.get_mut(&pane_id) else {
                    return;
                };
                let typed_combo = key_combo_from_event(self.modifiers, &event.logical_key);
                if let Some(text) =
                    crate::terminal_behavior::smart_copy_text(&self.config.terminal, typed_combo.as_ref(), &pane.vt)
                {
                    copy_to_clipboard(&mut self.clipboard, &text);
                    pane.vt.clear_selection();
                    self.selection_dirty = true;
                    return;
                }
                if self.modifiers.alt_key()
                    && !self.modifiers.control_key()
                    && !self.modifiers.shift_key()
                    && let Key::Character(text) = &event.logical_key
                    && let Some(number) = text.chars().next().and_then(|c| c.to_digit(10))
                    && (1..=9).contains(&number)
                {
                    self.switch_to_tab_number(number as usize);
                    return;
                }
                if self.modifiers.alt_key()
                    && !self.modifiers.control_key()
                    && !self.modifiers.shift_key()
                    && let Key::Named(named) = &event.logical_key
                    && let Some(direction) = alt_arrow_direction(named)
                {
                    self.navigate_focus(direction);
                    return;
                }
                if self.modifiers.control_key()
                    && self.modifiers.shift_key()
                    && !self.modifiers.alt_key()
                    && let Key::Named(named) = &event.logical_key
                    && let Some(direction) = alt_arrow_direction(named)
                {
                    self.resize_focused_pane(direction);
                    return;
                }
                if self.modifiers.alt_key()
                    && self.modifiers.shift_key()
                    && !self.modifiers.control_key()
                    && let Key::Named(named) = &event.logical_key
                    && let Some(direction) = alt_arrow_direction(named)
                {
                    self.swap_focused_pane(direction);
                    return;
                }
                if self.modifiers.shift_key()
                    && let Key::Named(named) = &event.logical_key
                    && let Some(scroll) = shift_scroll_shortcut(named)
                {
                    pane.vt.scroll(scroll);
                    self.scroll_dirty = true;
                    return;
                }
                if self.config.terminal.ime && self.ime.suppress_key(event.text.as_deref()) {
                    return;
                }
                let kitty_flags = pane.vt.kitty_flags();
                let app_cursor_keys = pane.vt.application_cursor_keys_active();
                let bytes = if kitty_flags != 0 {
                    let event_type = if event.repeat {
                        KittyEventType::Repeat
                    } else {
                        KittyEventType::Press
                    };
                    kitty_key_event_to_bytes(&event, self.modifiers, kitty_flags, event_type)
                        .or_else(|| key_event_to_bytes(&event, app_cursor_keys))
                } else {
                    key_event_to_bytes(&event, app_cursor_keys)
                };
                if let Some(bytes) = bytes {
                    if self.config.terminal.ime
                        && let Some(text) = event.text.as_deref()
                    {
                        self.ime.note_key_text(text, Instant::now());
                    }
                    if pane.vt.has_selection() {
                        pane.vt.clear_selection();
                        self.selection_dirty = true;
                    }
                    if crate::terminal_behavior::scroll_for_keystroke(&mut pane.vt, &self.config.terminal) {
                        self.scroll_dirty = true;
                    }
                    if self.broadcast_mode != BroadcastMode::Off {
                        self.write_to_tab_panes(&bytes);
                    } else {
                        pane.queue_write(&bytes);
                    }
                    self.completion_after_key(pane_id, &event);
                }
    }
}
