use eframe::egui;
use std::collections::HashMap;
use std::num::NonZeroU32;
use std::sync::Arc;
use windows_sys::Win32::Foundation::HWND;
use windows_sys::Win32::Graphics::Gdi::{
    GetDC, ReleaseDC, SetDIBitsToDevice, BITMAPINFO, BITMAPINFOHEADER, BI_RGB, DIB_RGB_COLORS,
};
use winit::application::ApplicationHandler;
use winit::event::WindowEvent;
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::raw_window_handle::{HasWindowHandle, RawWindowHandle};
use winit::window::{Window, WindowAttributes, WindowId};

struct SwTexture {
    width: usize,
    height: usize,
    pixels: Vec<[u8; 4]>,
}

struct SoftwareRenderer {
    textures: HashMap<egui::TextureId, SwTexture>,
    framebuffer: Vec<u32>,
    fb_width: usize,
    fb_height: usize,
}

impl SoftwareRenderer {
    fn new() -> Self {
        Self {
            textures: HashMap::new(),
            framebuffer: Vec::new(),
            fb_width: 0,
            fb_height: 0,
        }
    }

    fn apply_textures_delta(&mut self, delta: &egui::TexturesDelta) {
        for (id, image_delta) in &delta.set {
            let (w, h, pixels): (usize, usize, Vec<[u8; 4]>) = match &image_delta.image {
                egui::ImageData::Color(c) => {
                    let px: Vec<[u8; 4]> = c
                        .pixels
                        .iter()
                        .map(|p| [p.r(), p.g(), p.b(), p.a()])
                        .collect();
                    (c.width(), c.height(), px)
                }
                egui::ImageData::Font(f) => {
                    let px: Vec<[u8; 4]> = f
                        .srgba_pixels(None)
                        .map(|p| [p.r(), p.g(), p.b(), p.a()])
                        .collect();
                    (f.width(), f.height(), px)
                }
            };

            if let Some(pos) = image_delta.pos {
                if let Some(tex) = self.textures.get_mut(id) {
                    for y in 0..h {
                        let dy = pos[1] + y;
                        if dy >= tex.height {
                            continue;
                        }
                        for x in 0..w {
                            let dx = pos[0] + x;
                            if dx < tex.width {
                                tex.pixels[dy * tex.width + dx] = pixels[y * w + x];
                            }
                        }
                    }
                }
            } else {
                self.textures.insert(
                    *id,
                    SwTexture {
                        width: w,
                        height: h,
                        pixels,
                    },
                );
            }
        }
        for id in &delta.free {
            self.textures.remove(id);
        }
    }

    fn render(
        &mut self,
        width: usize,
        height: usize,
        pixels_per_point: f32,
        primitives: &[egui::ClippedPrimitive],
        clear_color: egui::Color32,
    ) {
        if width == 0 || height == 0 {
            return;
        }
        if self.fb_width != width || self.fb_height != height {
            self.fb_width = width;
            self.fb_height = height;
            self.framebuffer.resize(width * height, 0);
        }

        let clear_px = pack_bgra(clear_color.r(), clear_color.g(), clear_color.b());
        self.framebuffer.fill(clear_px);

        for prim in primitives {
            let clip = prim.clip_rect;
            let clip_x0 = ((clip.min.x * pixels_per_point).floor() as i32).max(0);
            let clip_y0 = ((clip.min.y * pixels_per_point).floor() as i32).max(0);
            let clip_x1 = ((clip.max.x * pixels_per_point).ceil() as i32).min(width as i32);
            let clip_y1 = ((clip.max.y * pixels_per_point).ceil() as i32).min(height as i32);
            if clip_x0 >= clip_x1 || clip_y0 >= clip_y1 {
                continue;
            }

            if let egui::epaint::Primitive::Mesh(mesh) = &prim.primitive {
                let tex = self.textures.get(&mesh.texture_id);
                let mut i = 0;
                let indices = &mesh.indices;
                while i + 2 < indices.len() {
                    if i + 5 < indices.len() {
                        if let Some((rx0, ry0, rx1, ry1, col)) = try_extract_solid_quad(
                            &mesh.vertices,
                            &indices[i..i + 6],
                            pixels_per_point,
                            clip_x0,
                            clip_y0,
                            clip_x1,
                            clip_y1,
                        ) {
                            fill_solid_rect(
                                &mut self.framebuffer,
                                width,
                                rx0,
                                ry0,
                                rx1,
                                ry1,
                                col,
                            );
                            i += 6;
                            continue;
                        }
                    }
                    let v0 = &mesh.vertices[indices[i] as usize];
                    let v1 = &mesh.vertices[indices[i + 1] as usize];
                    let v2 = &mesh.vertices[indices[i + 2] as usize];
                    rasterize_triangle(
                        &mut self.framebuffer,
                        width,
                        pixels_per_point,
                        clip_x0,
                        clip_y0,
                        clip_x1,
                        clip_y1,
                        v0,
                        v1,
                        v2,
                        tex,
                    );
                    i += 3;
                }
            }
        }
    }

    fn present_to_hwnd(&self, hwnd: HWND) {
        if self.fb_width == 0 || self.fb_height == 0 {
            return;
        }
        let mut bmi: BITMAPINFO = unsafe { std::mem::zeroed() };
        bmi.bmiHeader.biSize = std::mem::size_of::<BITMAPINFOHEADER>() as u32;
        bmi.bmiHeader.biWidth = self.fb_width as i32;
        bmi.bmiHeader.biHeight = -(self.fb_height as i32); // top-down
        bmi.bmiHeader.biPlanes = 1;
        bmi.bmiHeader.biBitCount = 32;
        bmi.bmiHeader.biCompression = BI_RGB;

        unsafe {
            let hdc = GetDC(hwnd);
            if !hdc.is_null() {
                SetDIBitsToDevice(
                    hdc,
                    0,
                    0,
                    self.fb_width as u32,
                    self.fb_height as u32,
                    0,
                    0,
                    0,
                    self.fb_height as u32,
                    self.framebuffer.as_ptr() as *const _,
                    &bmi,
                    DIB_RGB_COLORS,
                );
                ReleaseDC(hwnd, hdc);
            }
        }
    }
}

#[inline(always)]
fn pack_bgra(r: u8, g: u8, b: u8) -> u32 {
    (0xFF << 24) | ((r as u32) << 16) | ((g as u32) << 8) | (b as u32)
}

#[inline]
fn try_extract_solid_quad(
    verts: &[egui::epaint::Vertex],
    idx6: &[u32],
    ppp: f32,
    clip_x0: i32,
    clip_y0: i32,
    clip_x1: i32,
    clip_y1: i32,
) -> Option<(i32, i32, i32, i32, egui::Color32)> {
    let v = [
        &verts[idx6[0] as usize],
        &verts[idx6[1] as usize],
        &verts[idx6[2] as usize],
        &verts[idx6[3] as usize],
        &verts[idx6[4] as usize],
        &verts[idx6[5] as usize],
    ];
    let col = v[0].color;
    if v.iter().any(|vt| vt.color != col || vt.uv.x > 0.0015 || vt.uv.y > 0.0015) {
        return None;
    }

    let mut min_x = f32::INFINITY;
    let mut max_x = f32::NEG_INFINITY;
    let mut min_y = f32::INFINITY;
    let mut max_y = f32::NEG_INFINITY;
    for vt in v {
        min_x = min_x.min(vt.pos.x);
        max_x = max_x.max(vt.pos.x);
        min_y = min_y.min(vt.pos.y);
        max_y = max_y.max(vt.pos.y);
    }
    for vt in v {
        let on_x = (vt.pos.x - min_x).abs() < 0.01 || (vt.pos.x - max_x).abs() < 0.01;
        let on_y = (vt.pos.y - min_y).abs() < 0.01 || (vt.pos.y - max_y).abs() < 0.01;
        if !on_x || !on_y {
            return None;
        }
    }

    let x0 = ((min_x * ppp).round() as i32).max(clip_x0);
    let y0 = ((min_y * ppp).round() as i32).max(clip_y0);
    let x1 = ((max_x * ppp).round() as i32).min(clip_x1);
    let y1 = ((max_y * ppp).round() as i32).min(clip_y1);
    if x0 >= x1 || y0 >= y1 {
        return None;
    }
    Some((x0, y0, x1, y1, col))
}

#[inline]
fn fill_solid_rect(
    fb: &mut [u32],
    fb_w: usize,
    x0: i32,
    y0: i32,
    x1: i32,
    y1: i32,
    col: egui::Color32,
) {
    let sa = col.a();
    if sa == 0 {
        return;
    }
    let ux0 = x0 as usize;
    let ux1 = x1 as usize;
    if sa == 255 {
        let px = pack_bgra(col.r(), col.g(), col.b());
        for y in y0..y1 {
            let row = (y as usize) * fb_w;
            fb[row + ux0..row + ux1].fill(px);
        }
    } else {
        let sr = col.r() as u16;
        let sg = col.g() as u16;
        let sb = col.b() as u16;
        let inv_a = 255 - sa as u16;
        for y in y0..y1 {
            let row = (y as usize) * fb_w;
            for px in &mut fb[row + ux0..row + ux1] {
                let dst = *px;
                let dr = ((dst >> 16) & 0xFF) as u16;
                let dg = ((dst >> 8) & 0xFF) as u16;
                let db = (dst & 0xFF) as u16;
                let rr = (sr + (dr * inv_a) / 255).min(255) as u8;
                let rg = (sg + (dg * inv_a) / 255).min(255) as u8;
                let rb = (sb + (db * inv_a) / 255).min(255) as u8;
                *px = pack_bgra(rr, rg, rb);
            }
        }
    }
}

#[inline(always)]
fn edge(ax: f32, ay: f32, bx: f32, by: f32, cx: f32, cy: f32) -> f32 {
    (bx - ax) * (cy - ay) - (by - ay) * (cx - ax)
}

#[allow(clippy::too_many_arguments)]
fn rasterize_triangle(
    fb: &mut [u32],
    fb_w: usize,
    ppp: f32,
    clip_x0: i32,
    clip_y0: i32,
    clip_x1: i32,
    clip_y1: i32,
    v0: &egui::epaint::Vertex,
    v1: &egui::epaint::Vertex,
    v2: &egui::epaint::Vertex,
    tex: Option<&SwTexture>,
) {
    let x0 = v0.pos.x * ppp;
    let y0 = v0.pos.y * ppp;
    let x1 = v1.pos.x * ppp;
    let y1 = v1.pos.y * ppp;
    let x2 = v2.pos.x * ppp;
    let y2 = v2.pos.y * ppp;

    let area = edge(x0, y0, x1, y1, x2, y2);
    if area.abs() < 1e-4 {
        return;
    }
    let inv_area = 1.0 / area;
    let sign = if area > 0.0 { 1.0 } else { -1.0 };

    let min_x = (x0.min(x1).min(x2).floor() as i32).max(clip_x0);
    let max_x = (x0.max(x1).max(x2).ceil() as i32).min(clip_x1 - 1);
    let min_y = (y0.min(y1).min(y2).floor() as i32).max(clip_y0);
    let max_y = (y0.max(y1).max(y2).ceil() as i32).min(clip_y1 - 1);

    if min_x > max_x || min_y > max_y {
        return;
    }

    let c0 = v0.color;
    let c1 = v1.color;
    let c2 = v2.color;
    let uniform_color = c0 == c1 && c1 == c2;

    for py in min_y..=max_y {
        let fy = py as f32 + 0.5;
        let row_off = (py as usize) * fb_w;
        for px in min_x..=max_x {
            let fx = px as f32 + 0.5;
            let w0 = edge(x1, y1, x2, y2, fx, fy) * sign;
            if w0 < 0.0 {
                continue;
            }
            let w1 = edge(x2, y2, x0, y0, fx, fy) * sign;
            if w1 < 0.0 {
                continue;
            }
            let w2 = edge(x0, y0, x1, y1, fx, fy) * sign;
            if w2 < 0.0 {
                continue;
            }

            let b0 = w0 * inv_area * sign;
            let b1 = w1 * inv_area * sign;
            let b2 = w2 * inv_area * sign;

            let (vr, vg, vb, va) = if uniform_color {
                (c0.r(), c0.g(), c0.b(), c0.a())
            } else {
                (
                    (c0.r() as f32 * b0 + c1.r() as f32 * b1 + c2.r() as f32 * b2).clamp(0.0, 255.0) as u8,
                    (c0.g() as f32 * b0 + c1.g() as f32 * b1 + c2.g() as f32 * b2).clamp(0.0, 255.0) as u8,
                    (c0.b() as f32 * b0 + c1.b() as f32 * b1 + c2.b() as f32 * b2).clamp(0.0, 255.0) as u8,
                    (c0.a() as f32 * b0 + c1.a() as f32 * b1 + c2.a() as f32 * b2).clamp(0.0, 255.0) as u8,
                )
            };

            let (sr, sg, sb, sa) = if let Some(t) = tex {
                let u = (v0.uv.x * b0 + v1.uv.x * b1 + v2.uv.x * b2).clamp(0.0, 1.0);
                let v = (v0.uv.y * b0 + v1.uv.y * b1 + v2.uv.y * b2).clamp(0.0, 1.0);
                let tx = ((u * (t.width as f32 - 1.0)).round() as usize).min(t.width.saturating_sub(1));
                let ty = ((v * (t.height as f32 - 1.0)).round() as usize).min(t.height.saturating_sub(1));
                let tp = t.pixels[ty * t.width + tx];
                (
                    ((vr as u16 * tp[0] as u16) / 255) as u8,
                    ((vg as u16 * tp[1] as u16) / 255) as u8,
                    ((vb as u16 * tp[2] as u16) / 255) as u8,
                    ((va as u16 * tp[3] as u16) / 255) as u8,
                )
            } else {
                (vr, vg, vb, va)
            };

            if sa == 0 {
                continue;
            }
            let idx = row_off + px as usize;
            if sa == 255 {
                fb[idx] = pack_bgra(sr, sg, sb);
            } else {
                let dst = fb[idx];
                let dr = ((dst >> 16) & 0xFF) as u16;
                let dg = ((dst >> 8) & 0xFF) as u16;
                let db = (dst & 0xFF) as u16;
                let inv_a = 255 - sa as u16;
                let rr = (sr as u16 + (dr * inv_a) / 255).min(255) as u8;
                let rg = (sg as u16 + (dg * inv_a) / 255).min(255) as u8;
                let rb = (sb as u16 + (db * inv_a) / 255).min(255) as u8;
                fb[idx] = pack_bgra(rr, rg, rb);
            }
        }
    }
}

struct SwAppRunner<F>
where
    F: FnMut(&egui::Context),
{
    ctx: egui::Context,
    egui_state: Option<egui_winit::State>,
    window: Option<Arc<Window>>,
    renderer: SoftwareRenderer,
    app_fn: F,
    title: String,
    init_fn: Option<Box<dyn FnOnce(&egui::Context)>>,
    clear_color_fn: Box<dyn Fn() -> egui::Color32>,
}

impl<F> ApplicationHandler for SwAppRunner<F>
where
    F: FnMut(&egui::Context),
{
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.window.is_some() {
            return;
        }
        let attrs = WindowAttributes::default()
            .with_title(&self.title)
            .with_inner_size(winit::dpi::LogicalSize::new(1280.0, 800.0))
            .with_min_inner_size(winit::dpi::LogicalSize::new(860.0, 560.0));

        let Ok(win) = event_loop.create_window(attrs) else {
            event_loop.exit();
            return;
        };
        let win = Arc::new(win);
        let state = egui_winit::State::new(
            self.ctx.clone(),
            egui::ViewportId::ROOT,
            &win,
            Some(win.scale_factor() as f32),
            None,
            None,
        );
        if let Some(init) = self.init_fn.take() {
            init(&self.ctx);
        }
        win.request_redraw();
        self.egui_state = Some(state);
        self.window = Some(win);
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, _id: WindowId, event: WindowEvent) {
        let Some(win) = self.window.clone() else {
            return;
        };
        let Some(state) = &mut self.egui_state else {
            return;
        };

        let resp = state.on_window_event(&win, &event);
        if resp.repaint {
            win.request_redraw();
        }

        match event {
            WindowEvent::CloseRequested => {
                event_loop.exit();
            }
            WindowEvent::Resized(_) => {
                win.request_redraw();
            }
            WindowEvent::RedrawRequested => {
                let raw_input = state.take_egui_input(&win);
                let full_output = self.ctx.run(raw_input, |ctx| {
                    (self.app_fn)(ctx);
                });

                state.handle_platform_output(&win, full_output.platform_output);
                self.renderer.apply_textures_delta(&full_output.textures_delta);

                let sz = win.inner_size();
                let ppp = win.scale_factor() as f32;
                let primitives = self.ctx.tessellate(full_output.shapes, ppp);
                let clear = (self.clear_color_fn)();
                self.renderer.render(
                    sz.width as usize,
                    sz.height as usize,
                    ppp,
                    &primitives,
                    clear,
                );

                if let Ok(handle) = win.window_handle() {
                    if let RawWindowHandle::Win32(h) = handle.as_raw() {
                        self.renderer.present_to_hwnd(h.hwnd.get() as HWND);
                    }
                }

                if full_output.viewport_output.values().any(|v| v.repaint_delay.is_zero()) {
                    win.request_redraw();
                }
            }
            _ => {}
        }
    }
}

pub fn run_software_app<F>(
    title: &str,
    init_fn: impl FnOnce(&egui::Context) + 'static,
    app_fn: F,
    clear_color_fn: impl Fn() -> egui::Color32 + 'static,
) -> Result<(), String>
where
    F: FnMut(&egui::Context),
{
    let event_loop = EventLoop::new().map_err(|e| e.to_string())?;
    event_loop.set_control_flow(ControlFlow::Wait);

    let mut runner = SwAppRunner {
        ctx: egui::Context::default(),
        egui_state: None,
        window: None,
        renderer: SoftwareRenderer::new(),
        app_fn,
        title: title.to_string(),
        init_fn: Some(Box::new(init_fn)),
        clear_color_fn: Box::new(clear_color_fn),
    };

    // Keep NonZeroU32 referenced cleanly if needed
    let _ = NonZeroU32::new(1);
    event_loop.run_app(&mut runner).map_err(|e| e.to_string())
}
