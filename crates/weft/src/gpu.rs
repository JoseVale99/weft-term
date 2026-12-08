//! GPU front-end: tabs and split panes in a `winit` window, text rendered by
//! `glyphon` on `wgpu`.
//!
//! The state lives in [`crate::app::App`], the same one the TUI drives, so
//! spawning shells, routing keys, splitting panes and the palette behave
//! identically in both front-ends; only the drawing and the event mapping differ.
//! The grid of every visible pane is turned into runs of cells that share a
//! style, each run becoming one background quad and one shaped text area. The
//! cursor is a translucent block and the mouse selection a translucent layer on
//! top.

use std::io;

use glyphon::cosmic_text::{
    Attrs, AttrsList, Buffer, BufferLine, Color as TextColor, Family, LineEnding, Metrics, Shaping,
};
use glyphon::{
    Cache, Resolution, SwashCache, TextArea, TextAtlas, TextBounds, TextRenderer, Viewport,
};
use pollster::block_on;
use winit::application::ApplicationHandler;
use winit::dpi::{LogicalSize, PhysicalPosition};
use winit::event::{ElementState, MouseButton, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::keyboard::{Key as WKey, ModifiersState, NamedKey};
use winit::window::{Window, WindowId};

use weft_term::grid::{Cell, Color, Grid, Wide};
use weft_term::layout::Orientation;

mod appearance;
mod fps;
mod ime;
mod shaping;

use crate::app::{self, App, Message, PALETTE};
use crate::clipboard::Clipboard;
use crate::selection::Selection;
use crate::theme::{self, Theme};

const MARGIN: f32 = 8.0;
/// Maximum quads a frame may draw; each quad is six vertices of six floats.
const MAX_QUADS: usize = 32 * 1024;
/// Height of the tab strip above the panes, in cells.
const CHROME_HEIGHT: usize = 3;
/// Column where the palette overlay starts.
const PALETTE_COLUMN: usize = 2;
/// Row where the palette overlay starts, below the tab strip.
const PALETTE_ROW: usize = 3;
/// Rows reserved at the bottom for the status bar.
const STATUS_LINES: usize = 1;

/// One styled span of the grid: concrete colors, text and the attributes the
/// text renderer needs.
#[derive(Debug, PartialEq, Eq)]
pub struct Run {
    /// Column where the run starts.
    pub x: usize,
    /// Row of the run.
    pub y: usize,
    /// Screen text, wide characters collapsed to their first cell.
    pub text: String,
    /// Foreground as RGB bytes.
    pub fg: (u8, u8, u8),
    /// Background as RGB bytes; the theme background means "no quad".
    pub bg: (u8, u8, u8),
    pub bold: bool,
    pub italic: bool,
    pub underline: bool,
    pub strike: bool,
}

/// Resolves a grid color to concrete RGB bytes for drawing.
pub fn color_of(color: Color, foreground: bool, theme: &Theme) -> (u8, u8, u8) {
    match color {
        Color::Default => {
            if foreground {
                theme.foreground
            } else {
                theme.background
            }
        }
        Color::Indexed(index) if index < 16 => theme.palette[usize::from(index)],
        Color::Indexed(index) => {
            let level = |step: u8| -> u8 {
                if step == 0 {
                    0
                } else {
                    u8::try_from(40 * u16::from(step) + 55).unwrap_or(255)
                }
            };
            if index < 232 {
                let n = u16::from(index - 16);
                let (r, g, b) = (n / 36, (n / 6) % 6, n % 6);
                (level(r as u8), level(g as u8), level(b as u8))
            } else {
                let gray = u8::try_from(8 + 10 * (u16::from(index) - 232)).unwrap_or(238);
                (gray, gray, gray)
            }
        }
        Color::Rgb(r, g, b) => (r, g, b),
    }
}

/// Blends a foreground halfway into the background for the dim attribute.
fn dim(fg: (u8, u8, u8), bg: (u8, u8, u8)) -> (u8, u8, u8) {
    let mix = |f: u8, b: u8| u8::try_from((u16::from(f) + u16::from(b)) / 2).unwrap_or(b);
    (mix(fg.0, bg.0), mix(fg.1, bg.1), mix(fg.2, bg.2))
}

/// Same as cell_runs, offset by the pane origin on screen and optionally
/// inverting the cells covered by a selection.
pub fn cell_runs_at(
    grid: &Grid,
    theme: &Theme,
    origin: (usize, usize),
    selection: Option<&Selection>,
    offset: usize,
    covers: Option<&dyn Fn(usize, usize) -> bool>,
) -> Vec<Run> {
    let mut runs = Vec::new();
    for y in 0..grid.rows() {
        let row = grid.view_row(y, offset);
        let mut x = 0usize;
        while x < grid.cols() {
            let cell = row[x];
            if cell.wide == Wide::Trailing {
                x += 1;
                continue;
            }
            let (fg, bg, bold, italic) = style_at(&cell, theme, selection, covers, (x, y));
            let underline = cell.attrs.underline;
            let strike = cell.attrs.strike;
            let start = x;
            let mut text = String::new();
            while x < grid.cols() {
                let cell = row[x];
                if cell.wide == Wide::Trailing || cell.attrs.hidden {
                    x += 1;
                    continue;
                }
                let style = style_at(&cell, theme, selection, covers, (x, y));
                if style != (fg, bg, bold, italic)
                    || cell.attrs.underline != underline
                    || cell.attrs.strike != strike
                {
                    break;
                }
                text.push(cell.ch);
                x += 1;
            }
            runs.push(Run {
                x: origin.0 + start,
                y: origin.1 + y,
                text,
                fg,
                bg,
                bold,
                italic,
                underline,
                strike,
            });
        }
    }
    runs
}

/// Colors and weight resolved for one cell: foreground, background, bold,
/// italic.
type CellStyle = ((u8, u8, u8), (u8, u8, u8), bool, bool);

/// Resolves the drawing colors and attributes of one grid cell.
/// The colors of one cell: a search match wins over the cell's own colors, a
/// selection over those, and the theme fills in whatever the program left
/// unsaid.
fn style_at(
    cell: &Cell,
    theme: &Theme,
    selection: Option<&Selection>,
    covers: Option<&dyn Fn(usize, usize) -> bool>,
    (x, y): (usize, usize),
) -> CellStyle {
    if covers.is_some_and(|covers| covers(y, x)) {
        return (theme.foreground, theme.background, false, false);
    }
    style_of(cell, theme, selection.is_some_and(|s| s.contains(x, y)))
}

fn style_of(cell: &Cell, theme: &Theme, selected: bool) -> CellStyle {
    let mut fg = color_of(cell.fg, true, theme);
    let mut bg = color_of(cell.bg, false, theme);
    if cell.attrs.reverse != selected {
        std::mem::swap(&mut fg, &mut bg);
    }
    if cell.attrs.dim {
        fg = dim(fg, bg);
    }
    (fg, bg, cell.attrs.bold, cell.attrs.italic)
}

/// Appends the six clip-space vertices of an axis-aligned quad. The geometry
/// and the frame size make eight parameters; a struct would only rename them.
#[expect(clippy::too_many_arguments)]
fn push_quad(
    out: &mut Vec<u8>,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    color: (u8, u8, u8),
    width: f32,
    height: f32,
) {
    if out.len() + 6 * 6 * 4 > MAX_QUADS * 6 * 6 * 4 {
        return;
    }
    let (r, g, b) = (
        f32::from(color.0) / 255.0,
        f32::from(color.1) / 255.0,
        f32::from(color.2) / 255.0,
    );
    let clip = |vx: f32, vy: f32| [(2.0 * vx / width) - 1.0, 1.0 - (2.0 * vy / height)];
    // Two triangles: top-left, top-right, bottom-left; top-right, bottom-right, bottom-left.
    let quad = [
        [x, y],
        [x + w, y],
        [x, y + h],
        [x + w, y],
        [x + w, y + h],
        [x, y + h],
    ];
    for [vx, vy] in quad {
        let [cx, cy] = clip(vx, vy);
        for value in [cx, cy, r, g, b, 1.0] {
            out.extend_from_slice(&value.to_ne_bytes());
        }
    }
}

/// Rectangle of one pane in physical pixels.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Frame {
    x: u32,
    y: u32,
    width: u32,
    height: u32,
}

/// Where the palette sits: one line per entry plus a border.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct PaletteBox {
    column: usize,
    row: usize,
    width: usize,
    height: usize,
}

/// Everything needed to paint one frame: cell runs, pixel lines, the cursor
/// and the palette overlay.
#[derive(Debug)]
struct FramePlan {
    runs: Vec<Run>,
    panels: Vec<(Frame, (u8, u8, u8))>,
    lines: Vec<(Frame, (u8, u8, u8))>,
    cursor: Option<(usize, usize)>,
    /// Composition text and the cell it floats over.
    preedit: Option<(String, (usize, usize))>,
}

/// State the event loop owns for the window.
struct GpuState {
    window: Option<std::sync::Arc<Window>>,
    app: App,
    appearance: Option<appearance::Appearance>,
    renderer: Option<GpuRenderer>,
    font_size: f32,
    base_font_size: f32,
    line_height: f32,
    cell_width: f32,
    surface: (u32, u32),
    modifiers: ModifiersState,
    pointer: (f64, f64),
    selection: Option<Selection>,
    dragging: bool,
    clipboard: Clipboard,
    meter: fps::Meter,
    show_fps: bool,
    ime: ime::Ime,
    pending: std::sync::Arc<std::sync::Mutex<Vec<Message>>>,
    /// File watched for theme reloads.
    config_path: std::path::PathBuf,
    /// Last modification stamp seen; `None` while the file is missing.
    config_stamp: Option<std::time::SystemTime>,
}

struct GpuRenderer {
    device: wgpu::Device,
    queue: wgpu::Queue,
    surface: wgpu::Surface<'static>,
    adapter: wgpu::Adapter,
    atlas: TextAtlas,
    swash: SwashCache,
    text: TextRenderer,
    font_system: glyphon::FontSystem,
    viewport: Viewport,
    shaping: shaping::ShapingCache,
    quad_pipeline: wgpu::RenderPipeline,
    quad_buffer: wgpu::Buffer,
    cell_width: f32,
    font_size: f32,
}

impl GpuRenderer {
    fn new(
        window: &std::sync::Arc<Window>,
        size: (u32, u32),
        font_size: f32,
        line_height: f32,
    ) -> Self {
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
        // `Arc<Window>` implements `SurfaceTarget<'static>`, so the surface can
        // be stored without unsafe lifetime surgery.
        let surface = instance
            .create_surface(std::sync::Arc::clone(window))
            .expect("window surface");
        let adapter = block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::HighPerformance,
            compatible_surface: Some(&surface),
            force_fallback_adapter: false,
            apply_limit_buckets: false,
        }))
        .expect("no GPU adapter");
        let (device, queue) = block_on(adapter.request_device(&wgpu::DeviceDescriptor {
            label: Some("weft gpu"),
            required_features: wgpu::Features::empty(),
            required_limits: wgpu::Limits::default(),
            experimental_features: wgpu::ExperimentalFeatures::disabled(),
            memory_hints: wgpu::MemoryHints::default(),
            trace: wgpu::Trace::default(),
        }))
        .expect("no GPU device");
        let config = surface
            .get_default_config(&adapter, size.0.max(1), size.1.max(1))
            .expect("surface is presentable");
        surface.configure(&device, &config);

        let quad_shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("weft quad shader"),
            source: wgpu::ShaderSource::Wgsl(include_str!("gpu/quad.wgsl").into()),
        });
        let quad_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("weft quad layout"),
            bind_group_layouts: &[],
            immediate_size: 0,
        });
        let quad_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("weft quads"),
            layout: Some(&quad_layout),
            vertex: wgpu::VertexState {
                module: &quad_shader,
                entry_point: Some("vs_main"),
                compilation_options: Default::default(),
                buffers: &[Some(wgpu::VertexBufferLayout {
                    array_stride: 6 * 4,
                    step_mode: wgpu::VertexStepMode::Vertex,
                    attributes: &[
                        wgpu::VertexAttribute {
                            offset: 0,
                            format: wgpu::VertexFormat::Float32x2,
                            shader_location: 0,
                        },
                        wgpu::VertexAttribute {
                            offset: 2 * 4,
                            format: wgpu::VertexFormat::Float32x4,
                            shader_location: 1,
                        },
                    ],
                })],
            },
            fragment: Some(wgpu::FragmentState {
                module: &quad_shader,
                entry_point: Some("fs_main"),
                targets: &[Some(wgpu::ColorTargetState {
                    format: config.format,
                    blend: Some(wgpu::BlendState::ALPHA_BLENDING),
                    write_mask: wgpu::ColorWrites::COLOR,
                })],
                compilation_options: Default::default(),
            }),
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            multiview_mask: None,
            cache: None,
        });
        let quad_buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("weft quad buffer"),
            size: u64::try_from(MAX_QUADS * 6 * 6 * 4).expect("quad buffer size"),
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });

        let cache = Cache::new(&device);
        let mut atlas = TextAtlas::new(&device, &queue, &cache, config.format);
        let text = TextRenderer::new(&mut atlas, &device, wgpu::MultisampleState::default(), None);
        let mut font_system = glyphon::FontSystem::new();
        let swash = SwashCache::new();
        let viewport = Viewport::new(&device, &cache);
        let cell_width = measure_cell(&mut font_system, font_size, line_height);

        Self {
            device,
            queue,
            surface,
            adapter,
            atlas,
            swash,
            text,
            font_system,
            viewport,
            shaping: shaping::ShapingCache::new(),
            quad_pipeline,
            quad_buffer,
            cell_width,
            font_size,
        }
    }

    fn resize(&mut self, size: (u32, u32)) {
        let Some(config) =
            self.surface
                .get_default_config(&self.adapter, size.0.max(1), size.1.max(1))
        else {
            return;
        };
        self.surface.configure(&self.device, &config);
    }

    fn draw(&mut self, theme: &Theme, plan: &FramePlan, cell: (f32, f32)) {
        let runs = &plan.runs;
        let cursor = plan.cursor;
        let preedit = plan.preedit.as_ref();
        let (cell_width, line_height) = cell;
        let frame = match self.surface.get_current_texture() {
            wgpu::CurrentSurfaceTexture::Success(frame)
            | wgpu::CurrentSurfaceTexture::Suboptimal(frame) => frame,
            _ => return,
        };
        let width = f32::from(u16::try_from(frame.texture.width()).unwrap_or(u16::MAX));
        let height = f32::from(u16::try_from(frame.texture.height()).unwrap_or(u16::MAX));

        // Quads: panels, backgrounds, underlines, strikes and the cursor.
        let mut quads: Vec<u8> = Vec::new();
        for (panel, color) in &plan.panels {
            push_quad(
                &mut quads,
                panel.x as f32,
                panel.y as f32,
                panel.width as f32,
                panel.height as f32,
                *color,
                width,
                height,
            );
        }
        for run in runs {
            let x = MARGIN + cell_width * run.x as f32;
            let y = MARGIN + line_height * run.y as f32;
            let span = cell_width * run.text.chars().count() as f32;
            if run.bg != theme.background {
                push_quad(&mut quads, x, y, span, line_height, run.bg, width, height);
            }
            if run.underline {
                push_quad(
                    &mut quads,
                    x,
                    y + line_height - 2.0,
                    span,
                    2.0,
                    run.fg,
                    width,
                    height,
                );
            }
            if run.strike {
                push_quad(
                    &mut quads,
                    x,
                    y + line_height * 0.55,
                    span,
                    2.0,
                    run.fg,
                    width,
                    height,
                );
            }
        }
        for (frame, color) in &plan.lines {
            push_quad(
                &mut quads,
                frame.x as f32,
                frame.y as f32,
                frame.width as f32,
                frame.height as f32,
                *color,
                width,
                height,
            );
        }
        if let Some((cx, cy)) = cursor {
            let x = MARGIN + cell_width * cx as f32;
            let y = MARGIN + line_height * cy as f32;
            let (r, g, b) = (
                f32::from(theme.foreground.0) / 255.0,
                f32::from(theme.foreground.1) / 255.0,
                f32::from(theme.foreground.2) / 255.0,
            );
            // Translucent block so the character underneath stays readable.
            let clip = |vx: f32, vy: f32| [(2.0 * vx / width) - 1.0, 1.0 - (2.0 * vy / height)];
            let block = [
                [x, y],
                [x + cell_width, y],
                [x, y + line_height],
                [x + cell_width, y],
                [x + cell_width, y + line_height],
                [x, y + line_height],
            ];
            for [vx, vy] in block {
                let [cx, cy] = clip(vx, vy);
                for value in [cx, cy, r, g, b, 0.55] {
                    quads.extend_from_slice(&value.to_ne_bytes());
                }
            }
        }

        // Text areas: only runs whose text or style changed are re-shaped.
        let mut shaped: Vec<(shaping::Key, usize)> = Vec::with_capacity(runs.len());
        for (index, run) in runs.iter().enumerate() {
            if run.text.trim().is_empty() {
                continue;
            }
            shaped.push((shaping::Key::new(&run.text, run.bold, run.italic), index));
        }
        let mut keys: Vec<shaping::Key> = shaped.iter().map(|(key, _)| key.clone()).collect();
        if let Some((text, _)) = preedit {
            keys.push(shaping::Key::new(text, false, false));
        }
        let metrics = Metrics::new(self.font_size, line_height);
        self.shaping
            .ensure(&mut self.font_system, metrics, width, &keys);
        let mut text_areas: Vec<TextArea<'_>> = Vec::with_capacity(shaped.len());
        for (key, run_index) in &shaped {
            let run = &runs[*run_index];
            let buffer = self.shaping.get(key);
            text_areas.push(TextArea {
                buffer,
                left: MARGIN + cell_width * run.x as f32,
                top: MARGIN + line_height * run.y as f32,
                scale: 1.0,
                bounds: TextBounds {
                    left: 0,
                    top: 0,
                    right: i32::from(u16::try_from(width as u32).unwrap_or(u16::MAX)),
                    bottom: i32::from(u16::try_from(height as u32).unwrap_or(u16::MAX)),
                },
                default_color: TextColor::rgba(run.fg.0, run.fg.1, run.fg.2, 255),
                custom_glyphs: &[],
            });
        }
        if let Some((text, (cx, cy))) = preedit {
            // The composition floats over the grid with no backing quad, so it
            // reads as what the user is typing where they are typing.
            let key = shaping::Key::new(text, false, false);
            text_areas.push(TextArea {
                buffer: self.shaping.get(&key),
                left: MARGIN + cell_width * *cx as f32,
                top: MARGIN + line_height * *cy as f32,
                scale: 1.0,
                bounds: TextBounds {
                    left: 0,
                    top: 0,
                    right: i32::from(u16::try_from(width as u32).unwrap_or(u16::MAX)),
                    bottom: i32::from(u16::try_from(height as u32).unwrap_or(u16::MAX)),
                },
                default_color: TextColor::rgba(
                    theme.foreground.0,
                    theme.foreground.1,
                    theme.foreground.2,
                    255,
                ),
                custom_glyphs: &[],
            });
        }

        self.viewport.update(
            &self.queue,
            Resolution {
                width: u32::try_from(width as u64).unwrap_or(1),
                height: u32::try_from(height as u64).unwrap_or(1),
            },
        );
        let view = frame
            .texture
            .create_view(&wgpu::TextureViewDescriptor::default());
        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("weft frame"),
            });
        {
            let pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("weft background"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &view,
                    resolve_target: None,
                    depth_slice: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color {
                            r: f64::from(theme.background.0) / 255.0,
                            g: f64::from(theme.background.1) / 255.0,
                            b: f64::from(theme.background.2) / 255.0,
                            a: 1.0,
                        }),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            drop(pass);
        }
        if !quads.is_empty() {
            self.queue.write_buffer(&self.quad_buffer, 0, &quads);
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("weft quads"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &view,
                    resolve_target: None,
                    depth_slice: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Load,
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            pass.set_pipeline(&self.quad_pipeline);
            pass.set_vertex_buffer(0, self.quad_buffer.slice(..));
            let count = u32::try_from(quads.len() / (6 * 4)).unwrap_or(0);
            pass.draw(0..6, 0..count.min(MAX_QUADS as u32));
            drop(pass);
        }
        if self
            .text
            .prepare(
                &self.device,
                &self.queue,
                &mut self.font_system,
                &mut self.atlas,
                &self.viewport,
                text_areas,
                &mut self.swash,
            )
            .is_ok()
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("weft text"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &view,
                    resolve_target: None,
                    depth_slice: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Load,
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            let _ = self.text.render(&self.atlas, &self.viewport, &mut pass);
        }
        self.queue.submit([encoder.finish()]);
        self.queue.present(frame);
    }
}

/// Measures the advance width of a monospace glyph by shaping a short line.
fn measure_cell(font_system: &mut glyphon::FontSystem, font_size: f32, line_height: f32) -> f32 {
    let mut buffer = Buffer::new(font_system, Metrics::new(font_size, line_height));
    buffer.set_size(Some(400.0), Some(line_height * 2.0));
    buffer.lines.push(BufferLine::new(
        "MMMMMMMMMMMM".to_string(),
        LineEnding::Lf,
        AttrsList::new(&Attrs::new().family(Family::Monospace)),
        Shaping::Advanced,
    ));
    buffer.shape_until_scroll(font_system, false);
    let Some(layout) = buffer.layout_runs().find(|run| !run.glyphs.is_empty()) else {
        return font_size * 0.6;
    };
    let Some(first) = layout.glyphs.first() else {
        return font_size * 0.6;
    };
    let Some(last) = layout.glyphs.last() else {
        return font_size * 0.6;
    };
    ((last.x + last.w) - first.x) / 12.0
}

impl ApplicationHandler<UserEvent> for GpuState {
    fn new_events(&mut self, _event_loop: &ActiveEventLoop, cause: winit::event::StartCause) {
        if matches!(cause, winit::event::StartCause::ResumeTimeReached { .. }) {
            self.pump();
            self.request_redraw();
        }
    }
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.window.is_some() {
            return;
        }
        let attributes = winit::window::WindowAttributes::default()
            .with_title("weft")
            .with_inner_size(LogicalSize::new(900u32, 560u32));
        let window =
            std::sync::Arc::from(event_loop.create_window(attributes).expect("create window"));
        // Let the platform IME show its candidate list over the grid.
        window.set_ime_allowed(true);
        let size = window.inner_size();
        let scale = window.scale_factor() as f32;
        self.font_size = self.base_font_size * scale;
        self.line_height = (self.base_font_size + 7.0) * scale;
        let renderer = GpuRenderer::new(
            &window,
            (size.width, size.height),
            self.font_size,
            self.line_height,
        );
        self.cell_width = renderer.cell_width;
        self.surface = (size.width, size.height);
        self.renderer = Some(renderer);
        self.window = Some(window);
        self.apply_size(size.width, size.height);
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, _id: WindowId, event: WindowEvent) {
        match event {
            WindowEvent::Resized(size) => {
                self.apply_size(size.width, size.height);
                self.request_redraw();
            }
            WindowEvent::ScaleFactorChanged { scale_factor, .. } => {
                self.font_size = self.base_font_size * scale_factor as f32;
                self.line_height = (self.base_font_size + 7.0) * scale_factor as f32;
                if let Some(renderer) = &mut self.renderer {
                    renderer.font_size = self.font_size;
                    renderer.cell_width =
                        measure_cell(&mut renderer.font_system, self.font_size, self.line_height);
                    self.cell_width = renderer.cell_width;
                }
                if let Some(window) = &self.window {
                    let size = window.inner_size();
                    self.apply_size(size.width, size.height);
                }
                self.request_redraw();
            }
            WindowEvent::ModifiersChanged(event) => self.modifiers = event.state(),
            WindowEvent::Focused(focused) => {
                if let Some(window) = &self.window {
                    window.set_ime_allowed(focused);
                }
                self.ime.set_active(focused);
            }
            WindowEvent::Ime(event) => {
                match event {
                    winit::event::Ime::Commit(text) => {
                        if let ime::Action::Commit(text) = self.ime.commit(&text) {
                            if self.appearance.is_some()
                                || self.app.palette.is_some()
                                || self.app.picker.is_some()
                            {
                                // Navigation overlays own focus and accept no composed text.
                            } else if self.app.flow_input.is_some() {
                                self.app.flow_push(&text);
                            } else if let Some(search) = self.app.search.as_mut() {
                                search.push(&text);
                                self.app.refresh_search();
                            } else if let Some(panel) = self.app.agent.as_mut() {
                                if !panel.is_busy() {
                                    panel.push(&text);
                                }
                            } else {
                                let _ = self.app.write(text.as_bytes());
                            }
                        }
                    }
                    winit::event::Ime::Preedit(text, _) => {
                        self.ime.preedit(&text);
                    }
                    _ => {}
                }
                self.request_redraw();
            }
            WindowEvent::KeyboardInput { event, .. } => {
                self.on_key(&event);
                self.request_redraw();
            }
            WindowEvent::CursorMoved { position, .. } => {
                self.pointer_moved(position);
                self.request_redraw();
            }
            WindowEvent::MouseInput {
                state,
                button: MouseButton::Left,
                ..
            } => {
                match state {
                    ElementState::Pressed => self.pointer_pressed(),
                    ElementState::Released => self.pointer_released(),
                }
                self.request_redraw();
            }
            WindowEvent::MouseWheel { delta, .. } => {
                let lines = match delta {
                    winit::event::MouseScrollDelta::LineDelta(_, rows) => rows * 3.0,
                    winit::event::MouseScrollDelta::PixelDelta(at) => {
                        at.y as f32 / self.line_height.max(1.0)
                    }
                };
                let lines = lines as isize;
                if lines != 0 {
                    self.app.scroll_view(lines);
                    // The rows under the pointer changed, so a selection start
                    // would highlight text the user is no longer looking at.
                    self.selection = None;
                }
                self.request_redraw();
            }
            WindowEvent::CursorLeft { .. } => self.dragging = false,
            WindowEvent::CloseRequested => event_loop.exit(),
            WindowEvent::RedrawRequested => {
                self.pump();
                if self.app.quit {
                    event_loop.exit();
                    return;
                }
                self.frame();
            }
            _ => {}
        }
    }

    fn user_event(&mut self, event_loop: &ActiveEventLoop, _event: UserEvent) {
        self.pump();
        if self.app.quit {
            event_loop.exit();
            return;
        }
        self.request_redraw();
    }

    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        if self.app.quit {
            event_loop.exit();
        }
        let busy = self
            .app
            .agent
            .as_ref()
            .is_some_and(crate::panel::Panel::is_busy);
        event_loop.set_control_flow(if busy {
            ControlFlow::WaitUntil(std::time::Instant::now() + std::time::Duration::from_millis(33))
        } else {
            ControlFlow::Wait
        });
    }
}

impl GpuState {
    /// Applies a pixel size to the surface, the grid and the PTY in cells.
    fn apply_size(&mut self, width: u32, height: u32) {
        self.surface = (width, height);
        let Some(renderer) = &mut self.renderer else {
            return;
        };
        renderer.resize((width.max(1), height.max(1)));
        let cell_width = self.cell_width;
        let width_f = f32::from(u16::try_from(width).unwrap_or(u16::MAX));
        let height_f = f32::from(u16::try_from(height).unwrap_or(u16::MAX));
        let columns = ((width_f - 2.0 * MARGIN) / cell_width).max(2.0) as usize;
        let rows = ((height_f - 2.0 * MARGIN) / self.line_height).max(1.0) as usize;
        let rows = rows.saturating_sub(CHROME_HEIGHT + STATUS_LINES).max(1);
        self.app.resize((columns, rows));
    }

    fn request_redraw(&self) {
        if let Some(window) = &self.window {
            window.request_redraw();
        }
    }

    /// Drains the messages the reader threads queued. Returns whether anything
    /// changed, so the caller can skip a redraw.
    fn pump(&mut self) -> bool {
        self.app.poll_agent();
        // A scroll key split across reads waits at most one pump.
        let _ = self.app.flush_pending();
        let mut messages = Vec::new();
        match self.pending.lock() {
            Ok(mut pending) => messages.append(&mut pending),
            Err(_) => return false,
        }
        let mut dirty = !messages.is_empty();
        for message in messages {
            match message {
                Message::Output { tab, pane, bytes } => {
                    let _ = self.app.handle_output(tab, pane, &bytes);
                }
                Message::Closed { tab, pane } => {
                    self.app.handle_closed(tab, pane);
                }
                Message::Input(bytes) => {
                    let _ = self.app.handle_input(&bytes);
                }
                Message::InputClosed => {}
            }
        }
        if self.app.poll_children() {
            dirty = true;
        }
        dirty
    }

    /// Translates a pointer position in pixels to an absolute cell.
    fn cell_at(&self, point: (f64, f64)) -> Option<(usize, usize)> {
        let (width, height) = self.app.dimensions;
        let column = ((point.0 - f64::from(MARGIN)) / f64::from(self.cell_width)).floor();
        let line = ((point.1 - f64::from(MARGIN)) / f64::from(self.line_height)).floor();
        if column < 0.0 || line < 0.0 {
            return None;
        }
        let line = (line as usize).checked_sub(CHROME_HEIGHT)?;
        let column = column as usize;
        if column >= width || line >= height {
            return None;
        }
        Some((column, line))
    }

    fn pointer_pressed(&mut self) {
        if self.appearance.is_some() {
            let row = ((self.pointer.1 - f64::from(MARGIN)) / f64::from(self.line_height)).floor();
            let column =
                ((self.pointer.0 - f64::from(MARGIN)) / f64::from(self.cell_width)).floor();
            let mut preview = self.appearance.take().expect("appearance is open");
            let compact = appearance_compact(&self.app);
            let top_row = if compact { 0 } else { CHROME_HEIGHT };
            let action_row = top_row + if compact { 4 } else { 11 };
            let theme_row = top_row + if compact { 2 } else { 3 };
            let font_row = theme_row + 1;
            if column >= 2.0 && row == action_row as f64 {
                if column < 11.0 {
                    match preview.save(&self.config_path) {
                        Ok(()) => {
                            self.app.notice = "appearance saved".to_owned();
                            return;
                        }
                        Err(error) => self.app.notice = format!("appearance: {error}"),
                    }
                } else if column < 23.0 {
                    self.app.theme = preview.original_theme;
                    self.set_font_size(preview.original_size);
                    return;
                }
            } else if row == theme_row as f64 || row == font_row as f64 {
                let field = usize::from(row == font_row as f64);
                let line = &preview.lines()[field + 2];
                let left = line.find('<').map(|at| at + 2);
                let right = line.rfind('>').map(|at| at + 2);
                if left.is_some_and(|at| column == at as f64)
                    || right.is_some_and(|at| column == at as f64)
                {
                    preview.row = field;
                    preview.adjust(right.is_some_and(|at| column == at as f64));
                    self.app.theme = preview.theme();
                    self.set_font_size(f32::from(preview.font_size));
                }
            }
            self.appearance = Some(preview);
            return;
        }
        let top = f64::from(MARGIN);
        let toolbar_row = ((self.pointer.1 - top) / f64::from(self.line_height)).floor();
        let toolbar_column = ((self.pointer.0 - top) / f64::from(self.cell_width)).floor();
        if self.app.palette.is_none()
            && self.app.flow_input.is_none()
            && toolbar_row == 0.0
            && toolbar_column >= 0.0
        {
            if let Some(command) = toolbar_action(toolbar_column as usize, self.app.dimensions.0) {
                if command == app::Command::CycleTheme {
                    self.appearance = Some(appearance::Appearance::new(
                        self.app.theme,
                        self.base_font_size,
                    ));
                } else {
                    let _ = self.app.apply(command);
                }
            }
            return;
        }
        if self.app.palette.is_none() && self.app.flow_input.is_none() && toolbar_row == 1.0 {
            let column = ((self.pointer.0 - top) / f64::from(self.cell_width)).floor();
            if column >= 0.0
                && let Some(index) = tab_at_column(&self.app, column as usize)
            {
                self.app.focus_saved_tab(index);
                self.app.save_layout();
                self.selection = None;
                self.dragging = false;
            }
            return;
        }
        if self.app.palette.is_some() {
            let Some((column, row)) = self.cell_at(self.pointer) else {
                return;
            };
            let screen_row = row + CHROME_HEIGHT;
            if column < PALETTE_COLUMN || screen_row < PALETTE_ROW + 1 {
                return;
            }
            let (start, count) = palette_range(&self.app);
            let offset = screen_row - PALETTE_ROW - 1;
            if offset >= count {
                return;
            }
            let index = start + offset;
            if index >= PALETTE.len() {
                return;
            }
            let Some(palette) = self.app.palette.as_mut() else {
                return;
            };
            palette.select(index);
            let command = palette.choose();
            self.app.palette = None;
            let _ = self.app.apply(command);
            self.request_redraw();
            return;
        }
        let Some((column, row)) = self.cell_at(self.pointer) else {
            self.selection = None;
            return;
        };
        self.app.focus_at(column, row);
        self.selection = Some(Selection::new(self.app.tab().focus, column, row));
        self.dragging = true;
    }

    fn pointer_released(&mut self) {
        self.dragging = false;
        if self.selection.as_ref().is_some_and(Selection::is_empty) {
            self.selection = None;
        }
    }

    fn pointer_moved(&mut self, position: PhysicalPosition<f64>) {
        self.pointer = (position.x, position.y);
        if !self.dragging {
            return;
        }
        let Some(mut selection) = self.selection else {
            return;
        };
        let Some((column, row)) = self.cell_at(self.pointer) else {
            return;
        };
        let Some(rect) = self
            .app
            .layout()
            .panes
            .iter()
            .find(|(id, _)| *id == selection.pane)
            .map(|(_, rect)| *rect)
        else {
            return;
        };
        let column = column.clamp(rect.x, rect.x + rect.width.saturating_sub(1));
        let row = row.clamp(rect.y, rect.y + rect.height.saturating_sub(1));
        selection.update(column, row);
        self.selection = Some(selection);
    }

    fn set_font_size(&mut self, size: f32) {
        self.base_font_size = size.clamp(8.0, 48.0);
        let scale = self
            .window
            .as_ref()
            .map_or(1.0, |window| window.scale_factor() as f32);
        self.font_size = self.base_font_size * scale;
        self.line_height = (self.base_font_size + 7.0) * scale;
        if let Some(renderer) = &mut self.renderer {
            renderer.font_size = self.font_size;
            renderer.cell_width =
                measure_cell(&mut renderer.font_system, self.font_size, self.line_height);
            self.cell_width = renderer.cell_width;
        }
        let (width, height) = self.surface;
        self.apply_size(width, height);
        self.selection = None;
        self.request_redraw();
    }

    fn on_key(&mut self, event: &winit::event::KeyEvent) {
        if event.state != ElementState::Pressed {
            return;
        }
        let ctrl = self.modifiers.control_key();
        let shift = self.modifiers.shift_key();
        let alt = self.modifiers.alt_key();
        if self.appearance.is_some() {
            let mut preview = self.appearance.take().expect("appearance is open");
            match &event.logical_key {
                WKey::Named(NamedKey::Escape) => {
                    self.app.theme = preview.original_theme;
                    self.set_font_size(preview.original_size);
                    return;
                }
                WKey::Named(NamedKey::Enter) => match preview.save(&self.config_path) {
                    Ok(()) => {
                        self.app.notice = "appearance saved".to_owned();
                        return;
                    }
                    Err(error) => self.app.notice = format!("appearance: {error}"),
                },
                WKey::Named(NamedKey::ArrowUp | NamedKey::ArrowDown | NamedKey::Tab) => {
                    preview.row = 1 - preview.row;
                }
                WKey::Named(NamedKey::ArrowLeft) => preview.adjust(false),
                WKey::Named(NamedKey::ArrowRight) => preview.adjust(true),
                _ => {}
            }
            self.app.theme = preview.theme();
            self.set_font_size(f32::from(preview.font_size));
            self.appearance = Some(preview);
            return;
        }
        if ctrl && matches!(&event.logical_key, WKey::Character(text) if text.as_str() == ",") {
            self.appearance = Some(appearance::Appearance::new(
                self.app.theme,
                self.base_font_size,
            ));
            return;
        }
        if ctrl
            && !alt
            && let WKey::Character(text) = &event.logical_key
        {
            let size = match text.as_str() {
                "+" | "=" => Some(self.base_font_size + 1.0),
                "-" => Some(self.base_font_size - 1.0),
                "0" => Some(
                    weft_config::Config::load(&self.config_path)
                        .map_or(15.0, |config| f32::from(config.terminal.font_size)),
                ),
                _ => None,
            };
            if let Some(size) = size {
                self.set_font_size(size);
                return;
            }
        }

        if let Some(palette) = self.app.palette.as_mut() {
            match &event.logical_key {
                WKey::Named(NamedKey::ArrowUp) => palette.up(),
                WKey::Named(NamedKey::ArrowDown) => palette.down(),
                WKey::Named(NamedKey::Enter) => {
                    let command = palette.choose();
                    self.app.palette = None;
                    let _ = self.app.apply(command);
                }
                WKey::Named(NamedKey::Escape) | WKey::Named(NamedKey::F1) => {
                    self.app.palette = None;
                }
                _ => {}
            }
            return;
        }

        if self.app.picker.is_some() {
            match &event.logical_key {
                WKey::Named(NamedKey::ArrowUp) => self.app.picker_up(),
                WKey::Named(NamedKey::ArrowDown) => self.app.picker_down(),
                WKey::Named(NamedKey::Enter) => {
                    if let Err(error) = self.app.confirm_picker() {
                        eprintln!("weft: workflow: {error}");
                    }
                }
                WKey::Named(NamedKey::Escape) | WKey::Named(NamedKey::F1) => self.app.picker = None,
                _ => {}
            }
            self.request_redraw();
            return;
        }
        if self.app.agent.is_some() {
            if self
                .app
                .agent
                .as_ref()
                .is_some_and(|panel| panel.proposal().is_some())
            {
                match &event.logical_key {
                    WKey::Character(text) if text.eq_ignore_ascii_case("y") => {
                        if let Some(panel) = self.app.agent.as_mut() {
                            panel.approve(true);
                        }
                    }
                    WKey::Character(text) if text.eq_ignore_ascii_case("n") => {
                        if let Some(panel) = self.app.agent.as_mut() {
                            panel.approve(false);
                        }
                    }
                    WKey::Named(NamedKey::Escape) => {
                        if let Some(panel) = self.app.agent.as_mut() {
                            panel.approve(false);
                        }
                        self.app.agent = None;
                    }
                    _ => {}
                }
                self.request_redraw();
                return;
            }
            let busy = self.app.agent.as_ref().is_some_and(|panel| panel.is_busy());
            if ctrl
                && matches!(&event.logical_key, WKey::Character(text) if text.eq_ignore_ascii_case("r"))
            {
                let recent = self.app.recent_commands();
                let scrollback = self.app.scrollback_text();
                if let Some(panel) = self.app.agent.as_mut() {
                    let _ = panel.retry(recent, scrollback);
                }
                self.request_redraw();
                return;
            }
            match &event.logical_key {
                WKey::Named(NamedKey::Escape) if busy => {
                    if let Some(panel) = self.app.agent.as_mut() {
                        panel.cancel();
                    }
                }
                WKey::Named(NamedKey::Escape) => self.app.agent = None,
                WKey::Named(NamedKey::Enter) => {
                    let recent = self.app.recent_commands();
                    let scrollback = self.app.scrollback_text();
                    if let Some(panel) = self.app.agent.as_mut() {
                        let _ = panel.submit(recent, scrollback);
                    }
                }
                WKey::Named(NamedKey::F2) => self.app.agent = None,
                WKey::Named(NamedKey::Backspace) if !busy => {
                    if let Some(panel) = self.app.agent.as_mut() {
                        panel.backspace();
                    }
                }
                WKey::Named(NamedKey::Space) if !busy && !ctrl && !alt => {
                    if let Some(panel) = self.app.agent.as_mut() {
                        panel.push(" ");
                    }
                }
                WKey::Character(text) if !busy && !ctrl && !alt => {
                    if let Some(panel) = self.app.agent.as_mut() {
                        panel.push(text);
                    }
                }
                _ => {}
            }
            self.request_redraw();
            return;
        }

        if self.app.flow_input.is_some() {
            match &event.logical_key {
                WKey::Named(NamedKey::Escape) => self.app.flow_cancel(),
                WKey::Named(NamedKey::Backspace) => self.app.flow_backspace(),
                WKey::Named(NamedKey::Tab) => self.app.flow_advance(),
                WKey::Named(NamedKey::Space) if !ctrl && !alt => self.app.flow_push(" "),
                WKey::Named(NamedKey::Enter) => {
                    if let Err(error) = self.app.submit_flow() {
                        eprintln!("weft: workflow: {error}");
                    }
                }
                WKey::Character(text) if !ctrl && !alt => self.app.flow_push(text),
                _ => {}
            }
            self.request_redraw();
            return;
        }

        if matches!(event.logical_key, WKey::Named(NamedKey::F1)) {
            self.app.palette = Some(app::Palette::new());
            return;
        }
        if matches!(event.logical_key, WKey::Named(NamedKey::F2)) {
            self.app.toggle_agent();
            return;
        }
        if ctrl
            && shift
            && matches!(&event.logical_key, WKey::Character(text) if text.eq_ignore_ascii_case("a"))
        {
            self.app.toggle_agent();
            return;
        }

        if self.app.sidebar.is_some() {
            match &event.logical_key {
                WKey::Named(NamedKey::ArrowUp) => self.app.sidebar_up(),
                WKey::Named(NamedKey::ArrowDown) => self.app.sidebar_down(),
                WKey::Named(NamedKey::Enter) => {
                    if let Some(item) = self.app.sidebar_chosen() {
                        let _ = self.app.write(item.command.as_bytes());
                    }
                    self.app.sidebar = None;
                    self.app.relayout();
                }
                WKey::Named(NamedKey::Escape) => {
                    self.app.sidebar = None;
                    self.app.relayout();
                }
                _ => {}
            }
            self.request_redraw();
            return;
        }

        if ctrl
            && shift
            && let WKey::Character(text) = &event.logical_key
        {
            let command = match text.as_str().to_ascii_lowercase().as_str() {
                "c" => {
                    self.copy_selection();
                    return;
                }
                "v" => {
                    self.paste();
                    return;
                }
                "t" => Some(app::Command::NewTab),
                "x" => Some(app::Command::CloseTab),
                "w" => Some(app::Command::ClosePane),
                "d" => Some(app::Command::SplitDown),
                "e" => Some(app::Command::SplitRight),
                "n" => Some(app::Command::NextPane),
                // Caps. In the terminal the shell owns lowercase Ctrl-Z, so zoom
                // cannot share the byte-level undo shortcut.
                "z" => Some(app::Command::ToggleZoom),
                "s" => Some(app::Command::ToggleSessions),
                "f" => Some(app::Command::Find),
                "r" => Some(app::Command::CycleTheme),
                "q" => Some(app::Command::Quit),
                _ => None,
            };
            if let Some(command) = command {
                let _ = self.app.apply(command);
                return;
            }
        }

        if shift && matches!(event.logical_key, WKey::Named(NamedKey::PageUp)) {
            self.app
                .scroll_view(isize::try_from(self.app.dimensions.1).unwrap_or(0));
            self.selection = None;
            return;
        }
        if shift && matches!(event.logical_key, WKey::Named(NamedKey::PageDown)) {
            self.app
                .scroll_view(-isize::try_from(self.app.dimensions.1).unwrap_or(0));
            self.selection = None;
            return;
        }

        // While a composition is open the keys belong to the IME; sending them
        // as well would duplicate the text the commit already delivers.
        if self.ime.owns_keys() {
            return;
        }

        let bytes = key_bytes(event, ctrl, alt);
        if bytes.is_empty() {
            return;
        }
        // Ctrl-F opens the search while there is history to search, with or
        // without Shift; otherwise it stays the shell's business (forward
        // character in readline). The query is modal, so once it is open the
        // bytes go through the same input path the TUI uses.
        if ctrl
            && !alt
            && matches!(&event.logical_key, WKey::Character(text) if text.eq_ignore_ascii_case("f"))
        {
            match self.app.search {
                Some(_) => {}
                None if !shift => return,
                None => {
                    self.app.open_search();
                    if self.app.search.is_none() {
                        return;
                    }
                }
            }
        }
        if self.app.search.is_some() {
            let _ = self.app.handle_input(&bytes);
        } else {
            let _ = self.app.write(&bytes);
        }
    }

    fn copy_selection(&mut self) {
        let Some(selection) = self.selection else {
            return;
        };
        let Some(pane) = self
            .app
            .tab()
            .panes
            .iter()
            .find(|pane| pane.id == selection.pane)
        else {
            return;
        };
        let text = selection.text(&pane.terminal.grid);
        if text.is_empty() {
            return;
        }
        self.clipboard.copy(&text);
        self.app.notice = format!("copied {} characters", text.chars().count());
    }

    fn paste(&mut self) {
        let text = self.clipboard.paste();
        if text.is_empty() {
            return;
        }
        let focused = self.app.tab().focus;
        let bracketed = self
            .app
            .tab()
            .panes
            .iter()
            .find(|pane| pane.id == focused)
            .is_some_and(|pane| pane.terminal.bracketed_paste());
        let mut bytes = Vec::with_capacity(text.len() + 12);
        if bracketed {
            bytes.extend_from_slice(b"\x1b[200~");
        }
        bytes.extend_from_slice(text.as_bytes());
        if bracketed {
            bytes.extend_from_slice(b"\x1b[201~");
        }
        if self.app.write(&bytes).is_ok() {
            self.app.notice = "pasted".to_owned();
        }
    }

    /// Reloads the theme when the configuration file changed on disk.
    fn reload_config(&mut self) {
        if self.appearance.is_some() {
            return;
        }
        let stamp = std::fs::metadata(&self.config_path)
            .and_then(|metadata| metadata.modified())
            .ok();
        if stamp == self.config_stamp {
            return;
        }
        self.config_stamp = stamp;
        match weft_config::Config::load(&self.config_path) {
            Ok(config) => {
                self.app.theme = theme::resolve_config(&config);
                self.set_font_size(f32::from(config.terminal.font_size));
                self.app.notice = "appearance reloaded".to_owned();
            }
            Err(error) => self.app.notice = format!("config: {error}"),
        }
    }

    /// Paints one frame of the active tab.
    fn frame(&mut self) {
        self.reload_config();
        self.meter.tick();
        let sample = self.meter.sample();
        if let Some(window) = &self.window {
            let title = self.app.title();
            let title = match (self.show_fps, sample.or_else(|| self.meter.last())) {
                (true, Some(fps)) => format!("{title} - {fps:.1} fps"),
                _ => title,
            };
            window.set_title(&title);
        }
        let Some(renderer) = &mut self.renderer else {
            return;
        };
        let theme = self.app.theme;
        let cell = (self.cell_width, self.line_height);
        let tab = &self.app.tabs[self.app.active_tab];
        let layout = self.app.layout();
        let mut plan = FramePlan {
            runs: toolbar_runs(&self.app),
            panels: Vec::new(),
            lines: Vec::new(),
            cursor: None,
            preedit: None,
        };
        plan.runs
            .extend(tab_strip_runs(&self.app, self.app.dimensions.0));
        for (id, rect) in &layout.panes {
            let Some(pane) = tab.panes.iter().find(|pane| pane.id == *id) else {
                continue;
            };
            let selection = self.selection.filter(|selection| selection.pane == *id);
            let search = self.app.search.as_ref().filter(|_| *id == tab.focus);
            let covers = |row: usize, column: usize| search.is_some_and(|s| s.covers(row, column));
            let covers: &dyn Fn(usize, usize) -> bool = &covers;
            plan.runs.extend(cell_runs_at(
                &pane.terminal.grid,
                theme,
                (rect.x, rect.y + CHROME_HEIGHT),
                selection.as_ref(),
                pane.scroll,
                Some(covers),
            ));
            if *id == tab.focus && pane.scroll == 0 && pane.terminal.grid.cursor_visible {
                let position = pane.terminal.grid.cursor();
                plan.cursor = Some((rect.x + position.x, CHROME_HEIGHT + rect.y + position.y));
            }
        }
        if let (Some(text), Some(at)) = (self.ime.overlay(), plan.cursor) {
            plan.preedit = Some((text.to_owned(), at));
        }
        for segment in &layout.separators {
            plan.lines
                .push((separator_frame(segment, cell), theme.palette[8]));
        }
        plan.runs.extend(sidebar_runs(&self.app, cell));
        if self.app.sidebar_width() > 0 {
            plan.lines.push((
                Frame {
                    x: (MARGIN + cell.0 * self.app.area().width as f32) as u32,
                    y: (MARGIN + cell.1 * CHROME_HEIGHT as f32) as u32,
                    width: 1,
                    height: (cell.1 * self.app.dimensions.1 as f32) as u32,
                },
                theme.palette[8],
            ));
        }
        // Rule under the tab strip.
        let width = f32::from(u16::try_from(self.surface.0).unwrap_or(u16::MAX));
        plan.lines.push((
            Frame {
                x: MARGIN as u32,
                y: (MARGIN + cell.1 * CHROME_HEIGHT as f32 - 1.0) as u32,
                width: (width - 2.0 * MARGIN).max(0.0) as u32,
                height: 1,
            },
            theme.palette[8],
        ));
        if let Some(palette_box) = palette_box(&self.app) {
            draw_panel(
                &mut plan,
                cell,
                (palette_box.column, palette_box.row),
                (palette_box.width, palette_box.height),
                theme,
            );
            plan.runs.extend(palette_runs(&self.app));
        }
        if let Some((lines, selected)) = overlay_parts(&self.app) {
            let widest = lines
                .iter()
                .map(|line| line.chars().count())
                .max()
                .unwrap_or(12);
            let column = 1;
            let row = CHROME_HEIGHT + 1;
            draw_panel(
                &mut plan,
                cell,
                (column, row),
                (widest + 2, lines.len()),
                theme,
            );
            for (index, line) in lines.iter().enumerate() {
                let mut body: String = line.chars().take(widest).collect();
                let used = body.chars().count();
                if used < widest {
                    body.push_str(&" ".repeat(widest - used));
                }
                let highlight = selected == Some(index);
                plan.runs.push(Run {
                    x: column + 1,
                    y: row + index + 1,
                    text: body,
                    fg: if highlight {
                        theme.background
                    } else {
                        theme.foreground
                    },
                    bg: if highlight {
                        theme.foreground
                    } else {
                        theme.palette[0]
                    },
                    bold: highlight,
                    italic: false,
                    underline: false,
                    strike: false,
                });
            }
        }
        plan.runs.extend(search_runs(&self.app));
        plan.runs.extend(status_runs(&self.app));
        if let Some(preview) = &self.appearance {
            plan.runs.clear();
            plan.lines.clear();
            plan.panels.clear();
            plan.cursor = None;
            plan.preedit = None;
            let compact = appearance_compact(&self.app);
            let lines = appearance_lines(preview, compact);
            let top_row = if compact { 0 } else { CHROME_HEIGHT };
            let room = self.app.dimensions.0.saturating_sub(4).max(1);
            let width = lines
                .iter()
                .map(|line| line.chars().count())
                .max()
                .unwrap_or(1)
                .min(room);
            draw_panel(
                &mut plan,
                cell,
                (1, top_row),
                (width + 2, lines.len() + 2),
                theme,
            );
            for (index, line) in lines.iter().enumerate() {
                plan.runs.push(Run {
                    x: 2,
                    y: top_row + 1 + index,
                    text: line.chars().take(width).collect(),
                    fg: theme.foreground,
                    bg: theme.palette[0],
                    bold: index == 0,
                    italic: false,
                    underline: false,
                    strike: false,
                });
            }
        }
        renderer.draw(theme, &plan, cell);
        self.app.notice.clear();
    }
}

/// How the event loop wakes up when a reader thread has output.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum UserEvent {
    Wake,
}

/// Uses the drawn labels for hit testing so clipped tabs cannot receive clicks.
fn tab_at_column(app: &App, column: usize) -> Option<usize> {
    tab_strip_runs(app, app.dimensions.0)
        .iter()
        .position(|run| column >= run.x && column < run.x + label_width(&run.text))
        .map(|offset| tab_strip_start(app, app.dimensions.0) + offset)
}

fn appearance_compact(app: &App) -> bool {
    app.dimensions.1 + CHROME_HEIGHT + STATUS_LINES < CHROME_HEIGHT + 13
}

fn appearance_lines(preview: &appearance::Appearance, compact: bool) -> Vec<String> {
    let lines = preview.lines();
    if compact {
        [0, 2, 3, 10]
            .into_iter()
            .map(|index| lines[index].clone())
            .collect()
    } else {
        lines
    }
}

const TOOLBAR: [(&str, app::Command); 5] = [
    (" + Tab ", app::Command::NewTab),
    (" Split ", app::Command::SplitRight),
    (" History ", app::Command::ToggleSessions),
    (" Appearance ", app::Command::CycleTheme),
    (" Assistant ", app::Command::Agent),
];

fn toolbar_action(column: usize, width: usize) -> Option<app::Command> {
    let mut x = 8;
    for (label, command) in TOOLBAR {
        let end = x + label.len();
        if end > width {
            break;
        }
        if column >= x && column < end {
            return Some(command);
        }
        x = end + 1;
    }
    None
}

fn toolbar_runs(app: &App) -> Vec<Run> {
    let theme = app.theme;
    let mut runs = vec![Run {
        x: 1,
        y: 0,
        text: "weft".to_owned(),
        fg: theme.foreground,
        bg: theme.background,
        bold: true,
        italic: false,
        underline: false,
        strike: false,
    }];
    let mut x = 8;
    for (label, _) in TOOLBAR {
        if x + label.len() > app.dimensions.0 {
            break;
        }
        runs.push(Run {
            x,
            y: 0,
            text: label.to_owned(),
            fg: theme.foreground,
            bg: theme.palette[0],
            bold: false,
            italic: false,
            underline: false,
            strike: false,
        });
        x += label.len() + 1;
    }
    runs
}

fn label_width(text: &str) -> usize {
    text.chars().map(weft_term::grid::char_width).sum()
}

fn tab_label(tab: &app::Tab, room: usize) -> String {
    let prefix = if tab.pinned { " * " } else { " " };
    let mut label = prefix.to_owned();
    let mut used = label_width(prefix);
    for ch in tab.title.chars().filter(|ch| !ch.is_control()) {
        let advance = weft_term::grid::char_width(ch);
        if used + advance + 2 > room {
            break;
        }
        label.push(ch);
        used += advance;
    }
    label.push_str("  ");
    label
}

fn tab_strip_start(app: &App, width: usize) -> usize {
    let mut start = 0;
    let mut used = 1;
    for (index, tab) in app.tabs.iter().enumerate().take(app.active_tab + 1) {
        let span = label_width(&tab_label(tab, width.saturating_sub(1).min(28)));
        if used + span > width {
            start = index;
            used = 1;
        }
        used += span;
    }
    start
}

/// The tab strip across the top: ` 1:zsh 2:bash `, active tab inverted.
fn tab_strip_runs(app: &App, width: usize) -> Vec<Run> {
    let theme = app.theme;
    let mut runs = Vec::new();
    let mut x = 1usize;
    for (index, tab) in app
        .tabs
        .iter()
        .enumerate()
        .skip(tab_strip_start(app, width))
    {
        let label = tab_label(tab, width.saturating_sub(1).min(28));
        let active = index == app.active_tab;
        let span = label_width(&label);
        if x + span > width {
            break;
        }
        runs.push(Run {
            x,
            y: 1,
            text: label,
            fg: if active {
                theme.palette[4]
            } else {
                theme.foreground
            },
            bg: if active {
                theme.palette[0]
            } else {
                theme.background
            },
            bold: active,
            italic: false,
            underline: false,
            strike: false,
        });
        x += span;
    }
    runs
}

/// The search box: one row above the status line, the query followed by where
/// the current match is and the keys that step through the rest.
fn search_runs(app: &App) -> Vec<Run> {
    let Some(search) = &app.search else {
        return Vec::new();
    };
    let theme = app.theme;
    let widest = app.dimensions.0.saturating_sub(2).max(20);
    let body = match search.current() {
        None => format!(" find: {}_  no match  Esc", search.query()),
        Some(index) => format!(
            " find: {}_  {}/{}  Enter next  Esc",
            search.query(),
            index + 1,
            search.hits().len()
        ),
    };
    let mut body: String = body.chars().take(widest).collect();
    let used = body.chars().count();
    if used < widest {
        body.push_str(&" ".repeat(widest - used));
    }
    vec![Run {
        x: 1,
        y: CHROME_HEIGHT + app.dimensions.1,
        text: body,
        fg: theme.background,
        bg: theme.foreground,
        bold: true,
        italic: false,
        underline: false,
        strike: false,
    }]
}

/// The palette overlay: one full-width row per entry, the selection inverted.
fn palette_runs(app: &App) -> Vec<Run> {
    let Some(open) = &app.palette else {
        return Vec::new();
    };
    let theme = app.theme;
    let labels: Vec<&'static str> = PALETTE.iter().map(|(label, _)| *label).collect();
    let widest = labels
        .iter()
        .map(|label| label.chars().count())
        .max()
        .unwrap_or(12);
    let mut runs = Vec::with_capacity(labels.len());
    let (start, count) = palette_range(app);
    for (offset, label) in labels.iter().skip(start).take(count).enumerate() {
        let index = start + offset;
        let selected = index == open.selected();
        let marker = if selected { ">" } else { " " };
        runs.push(Run {
            x: PALETTE_COLUMN,
            y: PALETTE_ROW + 1 + offset,
            text: format!(" {marker} {label:<widest$} "),
            fg: if selected {
                theme.background
            } else {
                theme.foreground
            },
            bg: if selected {
                theme.foreground
            } else {
                theme.palette[0]
            },
            bold: selected,
            italic: false,
            underline: false,
            strike: false,
        });
    }
    runs
}

/// Session sidebar text, one padded run per row.
fn sidebar_runs(app: &App, cell: (f32, f32)) -> Vec<Run> {
    let width = app.sidebar_width();
    if width == 0 {
        return Vec::new();
    }
    let theme = app.theme;
    let _ = cell;
    let column = app.area().width + 1;
    let room = width.saturating_sub(1);
    let selected = app.sidebar.as_ref().map_or(0, |sidebar| sidebar.selected());
    let labels = app.sidebar_labels();
    let mut runs = Vec::with_capacity(labels.len() + 1);
    let mut push = |y: usize, index: Option<usize>, text: &str| {
        let mut body: String = text.chars().take(room).collect();
        let used = body.chars().count();
        if used < room {
            body.push_str(&" ".repeat(room - used));
        }
        let highlight = index == Some(selected);
        let (fg, bg) = if highlight {
            (theme.background, theme.foreground)
        } else {
            (theme.foreground, theme.background)
        };
        runs.push(Run {
            x: column,
            y: CHROME_HEIGHT + y,
            text: body,
            fg,
            bg,
            bold: index.is_none(),
            italic: false,
            underline: false,
            strike: false,
        });
    };
    push(0, None, " sessions");
    for (index, label) in labels.iter().enumerate() {
        if CHROME_HEIGHT + index + 1 >= app.dimensions.1 {
            break;
        }
        push(index + 1, Some(index), &format!(" {label}"));
    }
    runs
}

fn palette_range(app: &App) -> (usize, usize) {
    let height = app.dimensions.1 + CHROME_HEIGHT + STATUS_LINES;
    let count = height
        .saturating_sub(PALETTE_ROW + 2)
        .max(1)
        .min(PALETTE.len());
    let selected = app.palette.as_ref().map_or(0, app::Palette::selected);
    (selected.saturating_sub(count - 1), count)
}

/// Box that surrounds the palette, in cells.
fn palette_box(app: &App) -> Option<PaletteBox> {
    app.palette.as_ref()?;
    let widest = PALETTE
        .iter()
        .map(|(label, _)| label.chars().count())
        .max()
        .unwrap_or(12);
    Some(PaletteBox {
        column: PALETTE_COLUMN - 1,
        row: PALETTE_ROW,
        width: widest + 6,
        height: palette_range(app).1 + 2,
    })
}

/// Draws a filled panel with a one-cell border.
fn draw_panel(
    plan: &mut FramePlan,
    cell: (f32, f32),
    at: (usize, usize),
    size: (usize, usize),
    theme: &Theme,
) {
    let frame = Frame {
        x: (MARGIN + cell.0 * at.0 as f32) as u32,
        y: (MARGIN + cell.1 * at.1 as f32) as u32,
        width: (cell.0 * size.0 as f32) as u32,
        height: (cell.1 * size.1 as f32) as u32,
    };
    plan.panels.push((frame, theme.palette[0]));
    let border = theme.palette[8];
    for (x, y, width, height) in [
        (frame.x, frame.y, frame.width, 1),
        (frame.x, frame.y + frame.height - 1, frame.width, 1),
        (frame.x, frame.y, 1, frame.height),
        (frame.x + frame.width - 1, frame.y, 1, frame.height),
    ] {
        plan.lines.push((
            Frame {
                x,
                y,
                width,
                height,
            },
            border,
        ));
    }
}

/// Lines and selected row of whichever overlay is open.
fn overlay_parts(app: &App) -> Option<(Vec<String>, Option<usize>)> {
    if app.picker.is_some() {
        let mut lines = vec![format!(" {}", app.picker_title())];
        lines.extend(app.picker_labels());
        lines.push(" Up/Down choose | Enter open | Esc close".to_owned());
        return Some((lines, Some(app.picker_selected() + 1)));
    }
    if app.flow_input.is_some() {
        let lines = app.flow_lines();
        let field = app.flow_input.as_ref().map_or(0, |input| input.field());
        return Some((lines, Some(field + 1)));
    }
    if app.agent.is_some() {
        return Some((app.agent_lines(), None));
    }
    None
}

/// The status bar drawn on the last row of the window.
fn status_runs(app: &App) -> Vec<Run> {
    let theme = app.theme;
    let text = app.status_line();
    let width = app.dimensions.0;
    let mut body: String = text.chars().take(width).collect();
    let used = body.chars().count();
    if used < width {
        body.push_str(&" ".repeat(width - used));
    }
    vec![Run {
        x: 0,
        y: CHROME_HEIGHT + app.dimensions.1,
        text: body,
        fg: theme.foreground,
        bg: theme.palette[0],
        bold: false,
        italic: false,
        underline: false,
        strike: false,
    }]
}

/// Converts a separator in cell coordinates to a one-pixel line.
fn separator_frame(segment: &weft_term::layout::Segment, cell: (f32, f32)) -> Frame {
    let (cell_width, line_height) = cell;
    match segment.orientation {
        Orientation::Stacked => Frame {
            x: (MARGIN + cell_width * segment.x as f32) as u32,
            y: (MARGIN + line_height * (segment.y + CHROME_HEIGHT) as f32) as u32,
            width: (cell_width * segment.length as f32) as u32,
            height: 1,
        },
        Orientation::SideBySide => Frame {
            x: (MARGIN + cell_width * (segment.x as f32 + 0.5)) as u32,
            y: (MARGIN + line_height * (segment.y + CHROME_HEIGHT) as f32) as u32,
            width: 1,
            height: (line_height * segment.length as f32) as u32,
        },
    }
}

/// Translates a `winit` key into the byte stream the shell expects. Returns an
/// empty vector for keys the terminal does not map.
pub fn key_bytes(event: &winit::event::KeyEvent, ctrl: bool, alt: bool) -> Vec<u8> {
    if event.state != ElementState::Pressed {
        return Vec::new();
    }
    let mut bytes = Vec::new();
    if alt {
        bytes.push(0x1b);
    }
    match &event.logical_key {
        WKey::Character(text) => {
            if ctrl {
                let Some(c) = text.as_str().chars().next() else {
                    return Vec::new();
                };
                let code = c.to_ascii_uppercase() as u8;
                if (0x40..=0x5f).contains(&code) {
                    bytes.push(code - 0x40);
                    return bytes;
                }
                return Vec::new();
            }
            bytes.extend_from_slice(text.as_str().as_bytes());
        }
        WKey::Named(named) => {
            let sequence: &[u8] = match named {
                NamedKey::Enter => b"\r",
                NamedKey::Backspace => b"\x7f",
                NamedKey::Tab => b"\t",
                NamedKey::Escape => b"\x1b",
                NamedKey::ArrowUp => b"\x1b[A",
                NamedKey::ArrowDown => b"\x1b[B",
                NamedKey::ArrowRight => b"\x1b[C",
                NamedKey::ArrowLeft => b"\x1b[D",
                NamedKey::Home => b"\x1b[H",
                NamedKey::End => b"\x1b[F",
                NamedKey::Delete => b"\x1b[3~",
                NamedKey::PageUp => b"\x1b[5~",
                NamedKey::PageDown => b"\x1b[6~",
                NamedKey::Insert => b"\x1b[2~",
                NamedKey::Space => b" ",
                _ => return Vec::new(),
            };
            bytes.extend_from_slice(sequence);
        }
        _ => return Vec::new(),
    }
    bytes
}

/// Runs the GPU front-end until the window closes.
pub fn run(show_fps: bool) -> io::Result<()> {
    let config_path = crate::config_path();
    let config = match weft_config::Config::load(&config_path) {
        Ok(config) => config,
        Err(error) => {
            eprintln!("weft: invalid config: {error}");
            return Err(io::Error::other(error.to_string()));
        }
    };
    let config_stamp = std::fs::metadata(&config_path)
        .and_then(|metadata| metadata.modified())
        .ok();
    let theme = theme::resolve_config(&config);
    let shell = config
        .terminal
        .shell
        .clone()
        .filter(|shell| !shell.trim().is_empty())
        .unwrap_or_else(crate::platform::default_shell);

    let store = weft_store::Store::open_default()
        .map(|store| store.with_limits(config.store.history_limit, config.store.session_limit))
        .ok();
    // The previous run left a layout and a directory; both are hints, so a
    // store that cannot be read only costs the user a fresh window.
    let saved = store
        .as_ref()
        .and_then(|store| store.layout().ok())
        .flatten()
        .and_then(|record| weft_term::layout::WindowLayout::decode(&record));
    let (mut app, receiver) = match App::new_with_layout(&shell, (80, 22), theme, saved) {
        Ok(opened) => opened,
        Err(error) => {
            eprintln!("weft: could not start the shell: {error}");
            App::new(&shell, (80, 22), theme)?
        }
    };
    if let Some(store) = &store {
        app.set_sessions(
            store
                .recent_sessions(64)
                .unwrap_or_default()
                .into_iter()
                .map(|entry| app::SessionItem {
                    when: entry.when,
                    command: entry.command,
                    exit_code: entry.exit_code,
                })
                .collect(),
        );
    }
    if let Some(directory) = store.as_ref().and_then(weft_store::Store::last_directory)
        && std::path::Path::new(&directory).is_dir()
    {
        let _ = std::env::set_current_dir(&directory);
    }
    app.set_store(store);
    if let Some(focus) = app.saved_focus() {
        app.focus_saved_tab(focus);
    }
    app.restore_sidebar();
    app.set_flows(crate::load_flows());
    let pending = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
    let event_loop = EventLoop::<UserEvent>::with_user_event()
        .build()
        .expect("event loop");
    let proxy = event_loop.create_proxy();
    let queue = std::sync::Arc::clone(&pending);
    std::thread::spawn(move || {
        while let Ok(message) = receiver.recv() {
            match queue.lock() {
                Ok(mut messages) => messages.push(message),
                Err(_) => return,
            }
            if proxy.send_event(UserEvent::Wake).is_err() {
                break;
            }
        }
    });
    let mut state = GpuState {
        window: None,
        app,
        appearance: None,
        pending,
        renderer: None,
        font_size: f32::from(config.terminal.font_size),
        base_font_size: f32::from(config.terminal.font_size),
        line_height: f32::from(config.terminal.font_size) + 7.0,
        cell_width: 9.0,
        surface: (900, 560),
        modifiers: ModifiersState::default(),
        pointer: (0.0, 0.0),
        selection: None,
        dragging: false,
        clipboard: Clipboard::new(),
        meter: fps::Meter::new(),
        show_fps,
        ime: ime::Ime::new(),
        config_path,
        config_stamp,
    };
    event_loop.set_control_flow(ControlFlow::Wait);
    event_loop.run_app(&mut state).map_err(io::Error::other)?;
    println!("weft: gpu session ended");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn toolbar_actions_match_the_visible_buttons() {
        assert_eq!(toolbar_action(0, 80), None);
        assert_eq!(toolbar_action(8, 80), Some(app::Command::NewTab));
        assert_eq!(toolbar_action(15, 80), None);
        assert_eq!(toolbar_action(16, 80), Some(app::Command::SplitRight));
        assert_eq!(toolbar_action(8, 10), None);
    }

    #[test]
    fn tab_hits_follow_labels_and_ignore_clipped_tabs() {
        let (mut app, _receiver) = App::new_with_layout(
            &crate::platform::default_shell(),
            (80, 24),
            theme::resolve("weft-dark"),
            None,
        )
        .expect("shell");
        app.apply(crate::app::Command::NewTab).expect("tab");
        app.apply(crate::app::Command::TogglePinTab).expect("pin");
        let runs = tab_strip_runs(&app, 80);
        assert_eq!(tab_at_column(&app, 0), None);
        assert_eq!(tab_at_column(&app, runs[0].x), Some(0));
        assert_eq!(tab_at_column(&app, runs[1].x), Some(1));
        app.resize((runs[1].x, 24));
        assert_eq!(tab_at_column(&app, runs[1].x), None);
        app.resize((80, 8));
        let mut palette = app::Palette::new();
        palette.select(PALETTE.len() - 1);
        app.palette = Some(palette);
        let (start, count) = palette_range(&app);
        assert_eq!(start + count, PALETTE.len());
        let rows = palette_runs(&app);
        assert_eq!(rows.len(), count);
        assert!(rows.last().expect("last action").text.contains("Quit"));
        assert!(rows.last().expect("last row").y < 8 + CHROME_HEIGHT + STATUS_LINES);
    }
    use weft_term::vt::Terminal;

    #[test]
    fn cell_runs_offset_by_the_pane_origin() {
        let theme = theme::resolve("weft-dark");
        let mut terminal = Terminal::new(4, 2);
        terminal.feed(b"ab\r\ncd");
        let runs = cell_runs_at(&terminal.grid, theme, (3, 5), None, 0, None);
        assert_eq!(runs.len(), 2);
        assert_eq!((runs[0].x, runs[0].y), (3, 5));
        assert_eq!((runs[1].x, runs[1].y), (3, 6));
        assert_eq!(runs[0].text.trim_end(), "ab");
        assert_eq!(runs[1].text.trim_end(), "cd");
    }

    #[test]
    fn selection_inverts_only_the_covered_cells() {
        let theme = theme::resolve("weft-dark");
        let mut terminal = Terminal::new(4, 1);
        terminal.feed(b"abcd");
        let mut selection = Selection::new(0, 1, 0);
        selection.update(2, 0);
        let runs = cell_runs_at(&terminal.grid, theme, (0, 0), Some(&selection), 0, None);
        assert_eq!(runs.len(), 3);
        assert_eq!(runs[0].text, "a");
        assert_eq!(runs[0].bg, theme.background);
        assert_eq!(runs[1].text, "bc");
        assert_eq!(runs[1].fg, theme.background);
        assert_eq!(runs[1].bg, theme.foreground);
        assert_eq!(runs[2].text, "d");
        assert_eq!(runs[2].bg, theme.background);
    }
}
