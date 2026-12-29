//! GPU presentation of the live emulator framebuffer via a custom iced
//! `wgpu` shader primitive, plus a small pluggable **effect** framework that
//! does upscaling (hqx/mmpx) on the GPU.
//!
//! ## Why this exists
//!
//! The previous path rebuilt an `image::Handle::from_rgba` every emulator
//! vblank and handed it to iced's `image` widget. `from_rgba` mints a
//! fresh `Id::unique()` each call, and iced's wgpu image cache keys on
//! that id — so every single frame it **allocated** a new region in the
//! shared texture atlas, **uploaded** into it, and (on the next `trim`)
//! **freed** the previous frame's region. Frames at or above
//! `MAX_SYNC_SIZE` (2 MiB — i.e. hq4x) additionally detoured through the
//! async upload worker thread, whose upload racing the vsync-off present
//! is exactly the hq4x flicker documented in [`crate::platform::video`].
//!
//! A *stable* handle id can't fix this: iced only (re)uploads when its
//! cache doesn't already contain the id (`load_image` → `!cache.contains`),
//! so reusing an id would freeze the picture on the first frame's pixels.
//! The only way to update a texture in place is to own it ourselves.
//!
//! ## What this does
//!
//! We keep ONE persistent GPU texture sized to the **native** framebuffer
//! (240×160 for a GBA, a DS's arranged screens for a DS) and `queue.write_texture` the new pixels into it once per
//! frame — no atlas, no per-frame allocate/free, no worker detour. A
//! `revision` counter lets `prepare` skip the upload entirely when the
//! same frame is presented twice (e.g. a UI redraw with no new emu frame).
//!
//! Upscaling happens on the GPU: each [`Effect`] is a fragment shader that
//! samples the native texture and magnifies it while drawing (see
//! `shaders/*.wgsl`). So the uploaded texture is identical for every effect
//! and only the selected render pipeline changes. The widget is sized to
//! `native·scale` by the caller (`session::view`), the same rectangle the
//! old CPU upscalers produced, so the on-screen result matches.
//!
//! iced sets the render-pass **viewport** to the widget's bounds before
//! calling [`Primitive::draw`] (see `iced_wgpu`'s `lib.rs`: `set_viewport`
//! to `instance.bounds`), so a fullscreen triangle drawn in NDC lands
//! exactly on the widget with no transform uniform.
//!
//! Note: this is a `wgpu`-only widget. On a pure software (`tiny_skia`)
//! fallback it draws nothing — but Tango already forces a wgpu adapter
//! (DX12/Vulkan/Metal, or ANGLE/GLES via the `main.rs` fallback probe), so
//! in practice there is always a GPU backend behind this.

use std::{
    collections::HashMap,
    sync::{Arc, Mutex},
};

use crate::platform::video::ds_layout;

use iced::advanced::mouse;
use iced::widget::shader::{self, Viewport};
use iced::Rectangle;

/// The uploaded texture is always the session's native frame, and the
/// selected [`Effect`] magnifies it in the fragment shader.
/// The pixels arrive already CPU-expanded to RGBA8 (sessions publish
/// RGBA8 — see [`sango_session::Session::frame`]), so the shaders never
/// touch the console-native format — the texture hands them ready-made RGB.
const BYTES_PER_PIXEL: u32 = 4;

/// Opaque rendering implementation behind an [`Effect`].
pub(crate) trait EffectRenderer: Sync {
    fn compile(
        &self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        target: wgpu::TextureFormat,
        effect_id: &'static str,
    ) -> Box<dyn CompiledEffect>;
}

/// Fully-owned GPU state for one compiled effect. The shared framebuffer
/// pipeline only supplies the current source texture view.
pub(crate) trait CompiledEffect: std::fmt::Debug + Send + Sync {
    fn prepare(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        framebuffer: &wgpu::TextureView,
        texture_generation: u64,
    );

    fn draw(&self, render_pass: &mut wgpu::RenderPass<'_>);
}

/// Renderer for effects implemented entirely in WGSL.
#[derive(Debug)]
pub(crate) struct WgslRenderer {
    parts: &'static [&'static str],
}

impl WgslRenderer {
    pub(crate) const fn new(parts: &'static [&'static str]) -> Self {
        Self { parts }
    }
}

impl EffectRenderer for WgslRenderer {
    fn compile(
        &self,
        device: &wgpu::Device,
        _queue: &wgpu::Queue,
        target: wgpu::TextureFormat,
        effect_id: &'static str,
    ) -> Box<dyn CompiledEffect> {
        let bind_group_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("framebuffer effect bind group layout"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Texture {
                    sample_type: wgpu::TextureSampleType::Float { filterable: false },
                    view_dimension: wgpu::TextureViewDimension::D2,
                    multisampled: false,
                },
                count: None,
            }],
        });
        let pipeline = compile_render_pipeline(device, target, effect_id, &bind_group_layout, self.parts, &[]);
        Box::new(WgslCompiledEffect {
            pipeline,
            bind_group_layout,
            bind_group: None,
            texture_generation: None,
        })
    }
}

#[derive(Debug)]
struct WgslCompiledEffect {
    pipeline: wgpu::RenderPipeline,
    bind_group_layout: wgpu::BindGroupLayout,
    bind_group: Option<wgpu::BindGroup>,
    texture_generation: Option<u64>,
}

impl CompiledEffect for WgslCompiledEffect {
    fn prepare(
        &mut self,
        device: &wgpu::Device,
        _queue: &wgpu::Queue,
        framebuffer: &wgpu::TextureView,
        texture_generation: u64,
    ) {
        if self.texture_generation == Some(texture_generation) {
            return;
        }
        self.bind_group = Some(device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("framebuffer effect bind group"),
            layout: &self.bind_group_layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: wgpu::BindingResource::TextureView(framebuffer),
            }],
        }));
        self.texture_generation = Some(texture_generation);
    }

    fn draw(&self, render_pass: &mut wgpu::RenderPass<'_>) {
        let Some(bind_group) = &self.bind_group else {
            return;
        };
        render_pass.set_pipeline(&self.pipeline);
        render_pass.set_bind_group(0, bind_group, &[]);
        render_pass.draw(0..3, 0..1);
    }
}

/// A selectable GPU upscaler, defined as a named constant in
/// [`crate::platform::video::effects`] (e.g. `effects::hqx::HQ2X`). `id` is the
/// `config.video_filter` key; `name` is the picker label; `scale` is the
/// integer magnification the fragment shader emulates (used by
/// `session::view` to size the widget to the same rectangle the old CPU
/// upscalers produced). Rendering details live behind an opaque renderer.
#[derive(Clone, Copy)]
pub struct Effect {
    /// Stable identifier stored in `config.video_filter` ("" = pass-through,
    /// "hq2x", …); also keys the compiled-pipeline cache.
    pub id: &'static str,
    /// Picker label shown in settings.
    pub name: &'static str,
    pub scale: u32,
    renderer: &'static dyn EffectRenderer,
}

impl std::fmt::Debug for Effect {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Effect")
            .field("id", &self.id)
            .field("name", &self.name)
            .field("scale", &self.scale)
            .finish_non_exhaustive()
    }
}

impl Effect {
    pub(crate) const fn new(
        id: &'static str,
        name: &'static str,
        scale: u32,
        renderer: &'static dyn EffectRenderer,
    ) -> Self {
        Self {
            id,
            name,
            scale,
            renderer,
        }
    }

    fn compile(
        &self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        target: wgpu::TextureFormat,
    ) -> Box<dyn CompiledEffect> {
        self.renderer.compile(device, queue, target, self.id)
    }
}

/// Compile WGSL for an effect-owned bind group layout.
pub(crate) fn compile_render_pipeline(
    device: &wgpu::Device,
    target: wgpu::TextureFormat,
    effect_id: &'static str,
    bind_group_layout: &wgpu::BindGroupLayout,
    parts: &'static [&'static str],
    constants: &'static [(&'static str, f64)],
) -> wgpu::RenderPipeline {
    let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some(&format!("framebuffer shader: {effect_id}")),
        source: wgpu::ShaderSource::Wgsl(parts.join("\n").into()),
    });
    let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some(&format!("framebuffer pipeline layout: {effect_id}")),
        bind_group_layouts: &[bind_group_layout],
        push_constant_ranges: &[],
    });
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some(&format!("framebuffer pipeline: {effect_id}")),
        layout: Some(&pipeline_layout),
        vertex: wgpu::VertexState {
            module: &module,
            entry_point: Some("vs_main"),
            buffers: &[],
            compilation_options: wgpu::PipelineCompilationOptions::default(),
        },
        fragment: Some(wgpu::FragmentState {
            module: &module,
            entry_point: Some("fs_main"),
            targets: &[Some(wgpu::ColorTargetState {
                format: target,
                blend: Some(wgpu::BlendState::ALPHA_BLENDING),
                write_mask: wgpu::ColorWrites::ALL,
            })],
            compilation_options: wgpu::PipelineCompilationOptions {
                constants,
                ..Default::default()
            },
        }),
        primitive: wgpu::PrimitiveState {
            topology: wgpu::PrimitiveTopology::TriangleList,
            ..Default::default()
        },
        depth_stencil: None,
        multisample: wgpu::MultisampleState::default(),
        multiview: None,
        cache: None,
    })
}

/// A framebuffer ready to present. Cheap to clone — the pixels live behind
/// an `Arc`, so [`crate::session::view`] can rebuild this every redraw
/// without copying. `revision` is monotonic per real frame so the pipeline
/// can tell "same frame again" (skip upload) from "new frame" (upload).
/// `effect` selects which render pipeline draws it.
#[derive(Debug, Clone)]
pub struct Frame {
    pub pixels: Arc<Vec<u8>>,
    pub width: u32,
    pub height: u32,
    pub revision: u64,
    pub effect: &'static Effect,
    /// The session's main screen, when its frames may come in images
    /// shared with an OpenGL display renderer (see `gpu_share`): the
    /// newest such frame is shown instead of `pixels`.
    pub share_screen: Option<Arc<sango_session::Framebuffer>>,
}

impl Frame {
    /// A 1×1 opaque-black frame for "no frame yet" (between sessions and
    /// before the first vblank). One opaque-black RGBA8 texel, sampled over
    /// the whole widget, reads as a solid black pane. The fixed sentinel
    /// revision keeps it from re-uploading on every redraw; the pass-through
    /// effect draws it plainly.
    pub fn black() -> Self {
        Self {
            pixels: Arc::new(vec![0, 0, 0, 0xff]),
            width: 1,
            height: 1,
            revision: u64::MAX,
            effect: &crate::platform::video::effects::PASSTHROUGH,
            share_screen: None,
        }
    }
}

/// A DS frame laid out screen by screen ([`ds_layout`]) over the whole
/// widget, instead of stretched over it whole.
///
/// The layout is worked out where the drawing happens, in the window's
/// physical pixels (so integer scaling is integer on the screen, whatever
/// the OS and UI scale), and published back for the stylus and the touch
/// marker, so pointing and drawing always agree.
#[derive(Debug, Clone)]
pub struct DsPresent {
    pub params: ds_layout::Params,
    /// Sample smoothly where a screen's scale isn't whole.
    pub smooth: bool,
    pub published: Arc<Mutex<Option<Published>>>,
    /// The main game view's: its drawn area and how its panes are laid
    /// out there are remembered for the Graphics settings
    /// ([`ds_layout::remember_game_pane`]).
    pub game_view: bool,
    /// The game area of a Custom layout (`config::DsLayoutKey::index`)
    /// this widget covers whole: remembered for the screens editor and
    /// the settings' pixel positions ([`ds_layout::remember_game_area`]).
    pub area: Option<(usize, AreaOf)>,
    /// Two consoles' top screens laid out as one console's two, this
    /// widget drawing console `n`'s ([`ds_layout::Layout::joint_part`]).
    pub joint: Option<usize>,
    /// Two consoles one over the other over the whole widget, packed the
    /// screen gap apart ([`ds_layout::stacked_panes`]), this widget
    /// drawing console `n`'s (0 the upper one).
    pub stacked: Option<usize>,
    /// The strip (logical pixels) kept under consoles one over the other
    /// for a bar, which [`Self::stacked`] and [`Self::joint`] consoles may
    /// size their panes into where the screens still fit the widget.
    pub extra: f32,
}

/// How a [`DsPresent`] lays its consoles' panes out in a drawn area of
/// `w` × `h` physical pixels at `scale` physical pixels per logical one:
/// the area itself, but for [`DsPresent::stacked`] and [`DsPresent::joint`].
pub fn present_pane(ds: &DsPresent, w: f32, h: f32, scale: f32) -> ds_layout::GamePane {
    let (area, extra) = ((w, h), ds.extra * scale);
    match (ds.joint, ds.stacked) {
        (Some(_), _) => ds_layout::GamePane::Joint { area, extra },
        (None, Some(_)) => ds_layout::GamePane::Stacked {
            area,
            margin: SPLIT_MARGIN * scale,
            extra,
        },
        (None, None) => ds_layout::GamePane::Whole(area),
    }
}

/// The layout a [`DsPresent`] draws in a drawn area of `w` × `h`
/// physical pixels at `scale` physical pixels per logical one, and how
/// its panes are laid out there ([`present_pane`]).
pub fn present_layout(ds: &DsPresent, w: f32, h: f32, scale: f32) -> (ds_layout::Layout, ds_layout::GamePane) {
    let pane = present_pane(ds, w, h, scale);
    let console = ds.joint.or(ds.stacked).unwrap_or(0).min(1);
    let (offset, (pw, ph)) = pane.panes(ds.params)[console];
    let laid = match ds.joint {
        Some(console) => ds_layout::setup_joint(pw, ph, ds.params).joint_part(console),
        None => ds_layout::setup(pw, ph, ds.params),
    };
    (laid.translated(offset), pane)
}

/// How a pane's drawn area makes up its Custom layout's game area.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AreaOf {
    /// The pane is the whole area.
    Whole,
    /// The left of two side-by-side panes, with [`SPLIT_MARGIN`] outside
    /// each.
    LeftOfTwo,
    /// Two consoles one over the other, packed the screen gap apart over
    /// the whole area ([`ds_layout::stacked_panes`], [`SPLIT_MARGIN`]
    /// kept above and below): each console's pane is the whole area.
    TopOfTwo,
}

/// The margin (logical pixels) outside two panes side by side or
/// stacked, along the split.
pub const SPLIT_MARGIN: f32 = 12.0;

impl AreaOf {
    /// As [`ds_layout::GameArea`] keeps it.
    pub fn code(self) -> u8 {
        match self {
            Self::Whole => 0,
            Self::LeftOfTwo => 1,
            Self::TopOfTwo => 2,
        }
    }

    /// Back from [`Self::code`].
    pub fn from_code(code: u8) -> Self {
        match code {
            1 => Self::LeftOfTwo,
            2 => Self::TopOfTwo,
            _ => Self::Whole,
        }
    }

    /// The whole area for a pane `w` × `h` (physical) at `scale`
    /// physical pixels per logical one.
    pub fn whole(self, (w, h): (f32, f32), scale: f32) -> (f32, f32) {
        match self {
            Self::Whole | Self::TopOfTwo => (w, h),
            Self::LeftOfTwo => (w * 2.0 + 2.0 * SPLIT_MARGIN * scale, h),
        }
    }

    /// The two consoles' panes (offset, size; physical) in a whole area
    /// at `scale` physical pixels per logical one, both laid out with
    /// `params`, or the whole area for [`Self::Whole`]. One over the
    /// other, the panes may size into `extra` (physical) more height
    /// ([`ds_layout::stacked_panes`]).
    pub fn panes(
        self,
        (w, h): (f32, f32),
        scale: f32,
        params: ds_layout::Params,
        extra: f32,
    ) -> [ds_layout::Pane; 2] {
        let m = SPLIT_MARGIN * scale;
        match self {
            Self::Whole => [((0.0, 0.0), (w, h)); 2],
            Self::LeftOfTwo => {
                let pw = ((w - 2.0 * m) / 2.0).max(1.0);
                [((m, 0.0), (pw, h)), ((m + pw, 0.0), (pw, h))]
            }
            Self::TopOfTwo => ds_layout::stacked_panes(w, h, params, m, extra),
        }
    }
}

/// The layout a [`DsPresent`] widget was last drawn with.
#[derive(Debug, Clone)]
pub struct Published {
    /// In physical pixels from the drawn area's top-left.
    pub layout: ds_layout::Layout,
    /// Physical pixels per logical one.
    pub scale: f32,
    /// Where the drawn area starts inside the widget, in physical pixels
    /// (the widget's own edge rounded inward to whole pixels).
    pub origin: (f32, f32),
}

impl Published {
    /// A point in the widget's logical coordinates, in the layout's.
    pub fn to_layout(&self, (x, y): (f32, f32)) -> (f32, f32) {
        (x * self.scale - self.origin.0, y * self.scale - self.origin.1)
    }

    /// A point in the layout's coordinates, in the widget's logical ones.
    pub fn to_widget(&self, (x, y): (f32, f32)) -> (f32, f32) {
        ((x + self.origin.0) / self.scale, (y + self.origin.1) / self.scale)
    }
}

/// The iced [`shader::Program`] stored in the widget tree. Holds the frame
/// to present this redraw and hands it to a [`Primitive`] in `draw`.
#[derive(Debug)]
pub struct Program {
    frame: Frame,
    ds: Option<DsPresent>,
}

impl Program {
    pub fn new(frame: Frame) -> Self {
        Self { frame, ds: None }
    }

    /// A DS frame, laid out per [`DsPresent`].
    pub fn ds(frame: Frame, ds: DsPresent) -> Self {
        Self { frame, ds: Some(ds) }
    }
}

impl<Message> shader::Program<Message> for Program {
    type State = ();
    type Primitive = Primitive;

    fn draw(&self, _state: &(), _cursor: mouse::Cursor, _bounds: Rectangle) -> Primitive {
        Primitive {
            frame: self.frame.clone(),
            ds: self.ds.clone(),
        }
    }
}

/// A second, independent framebuffer surface — the replay PiP (the
/// opponent's screen).
///
/// `iced_wgpu` keys persistent pipeline state by primitive *type*: all
/// primitives of one type share a single [`Pipeline`], and ours holds a
/// single resident texture. Two [`Program`] widgets in one window would
/// therefore fight over that texture — each `prepare` uploads its own
/// frame and both draws sample whichever landed last. The PiP instead
/// draws through these delegation newtypes: identical logic, distinct
/// `TypeId`, so iced gives it its own [`Pipeline`] (and texture).
#[derive(Debug)]
pub struct PipProgram(Program);

impl PipProgram {
    pub fn new(frame: Frame) -> Self {
        Self(Program::new(frame))
    }

    pub fn ds(frame: Frame, ds: DsPresent) -> Self {
        Self(Program::ds(frame, ds))
    }
}

impl<Message> shader::Program<Message> for PipProgram {
    type State = ();
    type Primitive = PipPrimitive;

    fn draw(&self, state: &(), cursor: mouse::Cursor, bounds: Rectangle) -> PipPrimitive {
        PipPrimitive(shader::Program::<Message>::draw(&self.0, state, cursor, bounds))
    }
}

/// See [`PipProgram`].
#[derive(Debug)]
pub struct PipPrimitive(Primitive);

impl shader::Primitive for PipPrimitive {
    type Pipeline = PipPipeline;

    fn prepare(
        &self,
        pipeline: &mut PipPipeline,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        bounds: &Rectangle,
        viewport: &Viewport,
    ) {
        let started = std::time::Instant::now();
        self.0.prepare_main(&mut pipeline.0, device, queue, bounds, viewport);
        sango_session::diag::note_host(2, started.elapsed().as_micros() as u64);
    }

    fn draw(&self, pipeline: &PipPipeline, render_pass: &mut wgpu::RenderPass<'_>) -> bool {
        shader::Primitive::draw(&self.0, &pipeline.0, render_pass)
    }
}

/// See [`PipProgram`].
#[derive(Debug)]
pub struct PipPipeline(Pipeline);

impl shader::Pipeline for PipPipeline {
    fn new(device: &wgpu::Device, queue: &wgpu::Queue, format: wgpu::TextureFormat) -> Self {
        Self(<Pipeline as shader::Pipeline>::new(device, queue, format))
    }
}

/// The per-frame primitive. Carries the frame into `prepare`/`draw`; the
/// persistent GPU resources live in [`Pipeline`] (one per primitive type,
/// shared across all instances of that type — the main screen and the
/// replay PiP are distinct types for exactly this reason).
#[derive(Debug)]
pub struct Primitive {
    frame: Frame,
    ds: Option<DsPresent>,
}

impl Primitive {
    /// The DS layout applies: asked for, and the frame is the two-screen
    /// composite (not the placeholder before the first frame).
    fn ds(&self) -> Option<&DsPresent> {
        let (w, h) = (self.frame.width, self.frame.height);
        let scaled = w % DS_COMPOSITE.0 == 0 && w > 0 && h * DS_COMPOSITE.0 == w * DS_COMPOSITE.1;
        self.ds.as_ref().filter(|_| scaled)
    }
}

/// A DS's two screens side by side, top screen first: the composite
/// every DS session publishes.
pub const DS_COMPOSITE: (u32, u32) = (512, 192);

impl shader::Primitive for Primitive {
    type Pipeline = Pipeline;

    fn prepare(
        &self,
        pipeline: &mut Pipeline,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        bounds: &Rectangle,
        viewport: &Viewport,
    ) {
        let started = std::time::Instant::now();
        self.prepare_main(pipeline, device, queue, bounds, viewport);
        sango_session::diag::note_host(1, started.elapsed().as_micros() as u64);
    }

    fn draw(&self, pipeline: &Pipeline, render_pass: &mut wgpu::RenderPass<'_>) -> bool {
        if pipeline.ds_active {
            pipeline.draw_ds(render_pass);
        } else {
            pipeline.draw(render_pass, self.frame.effect);
        }
        // We drew into the existing pass; tell iced not to call `render`.
        true
    }
}

impl Primitive {
    /// [`shader::Primitive::prepare`]'s work, timed by it.
    fn prepare_main(
        &self,
        pipeline: &mut Pipeline,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        bounds: &Rectangle,
        viewport: &Viewport,
    ) {
        // The window is painting: the session's next frame message may go.
        crate::session::frame_painted();
        pipeline.upload(device, queue, &self.frame);
        pipeline.ensure(device, queue, self.frame.effect);
        // A DS frame at a higher resolution is reduced for the effect
        // first (`prepare_ds`).
        if self.ds().is_none() || self.frame.width <= DS_COMPOSITE.0 {
            pipeline.prepare_effect(device, queue, self.frame.effect);
        }
        pipeline.ds_active = false;
        if let Some(ds) = self.ds() {
            pipeline.prepare_ds(device, queue, &self.frame, ds, bounds, viewport.scale_factor());
        }
    }
}

/// Persistent wgpu state: one opaque compiled renderer per used [`Effect`],
/// plus a lazily (re)created texture that tracks the current framebuffer size.
#[derive(Debug)]
pub struct Pipeline {
    /// Compiled renderer, keyed by [`Effect::id`]. Populated lazily on first
    /// use so startup only pays for the pass-through effect.
    compiled: HashMap<&'static str, Box<dyn CompiledEffect>>,
    /// Render-pass target format, needed for the lazy pipeline builds.
    target_format: wgpu::TextureFormat,
    texture_generation: u64,
    texture: Option<FrameTexture>,
    /// The DS layout's resources, built on first use.
    ds: Option<DsGpu>,
    /// The last `prepare` laid out a DS frame (so `draw` places it).
    ds_active: bool,
    /// Shared images an OpenGL display renderer draws into, with the
    /// session screen they were offered on and the generation of the first.
    #[cfg(windows)]
    shared: Option<(crate::platform::video::gpu_share::SharedImages, Arc<sango_session::Framebuffer>, u64)>,
    /// Shared images can't be had (not Vulkan, or the driver said no),
    /// for this session screen.
    #[cfg(windows)]
    share_off: Option<Arc<sango_session::Framebuffer>>,
    /// The uploaded frame's texture, put aside while a shared image is
    /// shown in its place.
    cpu_stash: Option<FrameTexture>,
    /// The shared frame shown last.
    shown_share: Option<u64>,
    /// The uploaded frame on offer while it was shown: an older picture.
    share_over: Option<Arc<Vec<u8>>>,
}

/// GPU state for a DS frame laid out per screen: the filtered composite,
/// and the pass that places its screens.
#[derive(Debug)]
struct DsGpu {
    pipeline: wgpu::RenderPipeline,
    bind_group_layout: wgpu::BindGroupLayout,
    nearest: wgpu::Sampler,
    smooth: wgpu::Sampler,
    uniforms: wgpu::Buffer,
    /// The composite after the effect, at the effect's scale.
    filtered: Option<Filtered>,
    /// The unfiltered composite bound for the placement, for the
    /// pass-through effect (an identity copy, so the placement samples
    /// the uploaded frame itself), with the source texture generation.
    direct: Option<(u64, wgpu::BindGroup)>,
    /// The last `prepare` placed the unfiltered composite.
    use_direct: bool,
    /// For a frame at a higher resolution with a filter: made on first use.
    high: Option<HighRes>,
    /// The last `prepare` placed such a frame.
    use_high: bool,
    /// Where `draw` puts the layout, in physical pixels, and how many
    /// screens it draws.
    viewport: (f32, f32, f32, f32),
    count: u32,
}

#[derive(Debug)]
struct Filtered {
    view: wgpu::TextureView,
    bind_group: wgpu::BindGroup,
    size: (u32, u32),
    /// What it holds.
    holds: Option<Holds>,
}

/// What a [`Filtered`] was drawn from: (frame revision, effect, source
/// texture generation, shared frame shown).
type Holds = (u64, &'static str, u64, Option<u64>);

/// What filters a DS frame drawn at a higher resolution (an OpenGL display
/// renderer's). The pixel art filters are for the DS's own pixels, so the
/// frame is reduced to them (`ds_reduce.wgsl`) and filtered, and the
/// placement (`fs_mixed` in `ds_place.wgsl`) shows the filter's picture
/// where the frame is plain DS pixels (its 2D), and the frame itself where
/// the higher resolution drew more (its 3D).
#[derive(Debug)]
struct HighRes {
    reduce: wgpu::RenderPipeline,
    reduce_layout: wgpu::BindGroupLayout,
    /// The reduced frame, and its generation for the effect's binding.
    native: wgpu::TextureView,
    native_generation: u64,
    place: wgpu::RenderPipeline,
    place_layout: wgpu::BindGroupLayout,
    /// The frame, the filter's picture and the reduced frame bound for the
    /// placement, with the frame's texture generation and the effect.
    bound: Option<(u64, &'static str, wgpu::BindGroup)>,
}

/// The current framebuffer texture and view, sized to the frame.
#[derive(Debug)]
struct FrameTexture {
    texture: wgpu::Texture,
    view: wgpu::TextureView,
    generation: u64,
    width: u32,
    height: u32,
    /// Revision of the pixels currently resident, or `None` if just
    /// (re)created and not yet written.
    revision: Option<u64>,
}

impl shader::Pipeline for Pipeline {
    fn new(_device: &wgpu::Device, _queue: &wgpu::Queue, format: wgpu::TextureFormat) -> Self {
        Self {
            // Built lazily in `ensure` as effects are selected, then retained
            // so switching filters never recompiles an already-used shader.
            compiled: HashMap::new(),
            target_format: format,
            texture_generation: 0,
            texture: None,
            ds: None,
            ds_active: false,
            #[cfg(windows)]
            shared: None,
            #[cfg(windows)]
            share_off: None,
            cpu_stash: None,
            shown_share: None,
            share_over: None,
        }
    }
}

impl Pipeline {
    /// Ensure a texture of the right size exists and holds `frame`'s pixels.
    /// The framebuffer texture is always the native frame — only a new
    /// session or screen arrangement resizes it — and uploads only when
    /// the resident revision differs from the frame's.
    fn upload(&mut self, device: &wgpu::Device, queue: &wgpu::Queue, frame: &Frame) {
        #[cfg(windows)]
        if self.show_shared(device, queue, frame) {
            return;
        }
        // Back to uploaded frames: the uploaded texture comes back (a
        // shared image is never written here).
        if self.shown_share.take().is_some() {
            self.texture = self.cpu_stash.take();
            self.share_over = None;
        }
        let needs_new = match &self.texture {
            Some(t) => t.width != frame.width || t.height != frame.height,
            None => true,
        };

        if needs_new {
            let texture = device.create_texture(&wgpu::TextureDescriptor {
                label: Some("framebuffer texture"),
                size: wgpu::Extent3d {
                    width: frame.width,
                    height: frame.height,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                // The uploaded pixels are 8-bit sRGB-encoded (the GBA's
                // native palette, CPU-expanded from BGR555). Matching the
                // texture's gamma to the render target's replaces the old
                // in-shader decode: an sRGB view makes `textureLoad` return
                // linear, which the sRGB target re-encodes on write; a
                // linear (web-colors) target reads the encoded value
                // unchanged. Same values either way, now decoded in
                // fixed-function hardware.
                format: if self.target_format.is_srgb() {
                    wgpu::TextureFormat::Rgba8UnormSrgb
                } else {
                    wgpu::TextureFormat::Rgba8Unorm
                },
                usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
                view_formats: &[],
            });
            let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
            self.texture_generation = self.texture_generation.wrapping_add(1);
            self.texture = Some(FrameTexture {
                texture,
                view,
                generation: self.texture_generation,
                width: frame.width,
                height: frame.height,
                revision: None,
            });
        }

        let tex = self.texture.as_mut().expect("texture just ensured");
        if tex.revision == Some(frame.revision) {
            return; // same frame already resident — nothing to upload
        }
        sango_session::diag::note_drawn();

        // `write_texture` (unlike `copy_buffer_to_texture`) imposes no
        // 256-byte row-alignment requirement, so a 240-wide (960 B/row at 4
        // bytes/pixel) GBA frame uploads directly.
        queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture: &tex.texture,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            &frame.pixels,
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(frame.width * BYTES_PER_PIXEL),
                rows_per_image: Some(frame.height),
            },
            wgpu::Extent3d {
                width: frame.width,
                height: frame.height,
                depth_or_array_layers: 1,
            },
        );
        tex.revision = Some(frame.revision);
    }

    /// Show the newest frame an OpenGL display renderer drew into a shared
    /// image, offering the images first if need be. `false`: show the
    /// uploaded frame (none offered, none drawn yet, or not to be had).
    #[cfg(windows)]
    fn show_shared(&mut self, device: &wgpu::Device, queue: &wgpu::Queue, frame: &Frame) -> bool {
        use crate::platform::video::gpu_share::SharedImages;
        let Some(screen) = &frame.share_screen else {
            if let Some((_, old, _)) = self.shared.take() {
                old.set_share(None);
            }
            return false;
        };
        if self.share_off.as_ref().is_some_and(|s| Arc::ptr_eq(s, screen)) {
            return false;
        }
        // Images of the frame's size, offered on this screen. A frame
        // that doesn't fit them comes uploaded (the console reads back
        // what doesn't fit), and new images are made at its size.
        let fits = self.shared.as_ref().is_some_and(|(images, on, _)| {
            Arc::ptr_eq(on, screen) && images.share.width == frame.width && images.share.height == frame.height
        });
        if !fits {
            if let Some((_, old, _)) = self.shared.take() {
                old.set_share(None);
            }
            let format = if self.target_format.is_srgb() {
                wgpu::TextureFormat::Rgba8UnormSrgb
            } else {
                wgpu::TextureFormat::Rgba8Unorm
            };
            match SharedImages::new(device, queue, frame.width, frame.height, format) {
                Some(images) => {
                    screen.set_share(Some(images.share.clone()));
                    let base = self.texture_generation.wrapping_add(1);
                    self.texture_generation = self.texture_generation.wrapping_add(images.textures.len() as u64);
                    log::info!("display share: {} images of {}x{}", images.textures.len(), frame.width, frame.height);
                    self.shared = Some((images, screen.clone(), base));
                }
                None => {
                    log::info!("display share: not available; frames are copied");
                    self.share_off = Some(screen.clone());
                    return false;
                }
            }
        }
        let (images, on, base) = self.shared.as_ref().expect("made above");
        if images.share.failed() {
            log::warn!("display share: the OpenGL driver could not use the images; frames are copied");
            on.set_share(None);
            self.share_off = Some(on.clone());
            self.shared = None;
            return false;
        }
        let Some((slot, number)) = images.share.show() else {
            // No shared frame just now (the console is back to frames read
            // back, or the images are new): the last one stays up until an
            // uploaded frame newer than it is here.
            return self.shown_share.is_some() && self.share_over.as_ref().is_some_and(|p| Arc::ptr_eq(p, &frame.pixels));
        };
        if self.share_over.as_ref().is_none_or(|p| !Arc::ptr_eq(p, &frame.pixels)) {
            self.share_over = Some(frame.pixels.clone());
        }
        if self.shown_share != Some(number) {
            sango_session::diag::note_drawn();
        }
        let shown = FrameTexture {
            texture: images.textures[slot].clone(),
            view: images.views[slot].clone(),
            generation: base.wrapping_add(slot as u64),
            width: images.share.width,
            height: images.share.height,
            revision: Some(frame.revision),
        };
        // The uploaded texture waits aside, in case frames come uploaded
        // again.
        let old = self.texture.replace(shown);
        if self.shown_share.is_none() {
            self.cpu_stash = old;
        }
        self.shown_share = Some(number);
        true
    }

    /// Compile `effect`'s pipeline if it hasn't been built yet. Called from
    /// `prepare`, before `draw`; already-used effects remain cached.
    fn ensure(&mut self, device: &wgpu::Device, queue: &wgpu::Queue, effect: &'static Effect) {
        if self.compiled.contains_key(effect.id) {
            return;
        }
        let pipeline = effect.compile(device, queue, self.target_format);
        self.compiled.insert(effect.id, pipeline);
    }

    fn prepare_effect(&mut self, device: &wgpu::Device, queue: &wgpu::Queue, effect: &'static Effect) {
        let Some(texture) = &self.texture else {
            return;
        };
        let Some(compiled) = self.compiled.get_mut(effect.id) else {
            return;
        };
        compiled.prepare(device, queue, &texture.view, texture.generation);
    }

    /// Lay out a DS frame for `bounds`: filter the composite into its own
    /// texture (once per frame and effect), place the screens per the
    /// layout in physical pixels, and publish the layout.
    fn prepare_ds(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        frame: &Frame,
        ds: &DsPresent,
        bounds: &Rectangle,
        scale: f32,
    ) {
        let Some(texture_generation) = self.texture.as_ref().map(|t| t.generation) else {
            return;
        };
        let target_format = self.target_format;
        let gpu = self.ds.get_or_insert_with(|| DsGpu::new(device, target_format));

        // The pass-through effect only copies: place the uploaded frame
        // itself, no pass and no second full-size texture. The LCD filter
        // does too: its grid has to follow the magnified pixels, so the
        // placement draws it.
        let lcd = frame.effect.id == crate::platform::video::effects::lcd::LCD.id;
        gpu.use_direct = lcd || frame.effect.id == crate::platform::video::effects::PASSTHROUGH.id;
        gpu.use_high = !gpu.use_direct && frame.width > DS_COMPOSITE.0;
        if !gpu.use_high {
            gpu.high = None;
        }
        if gpu.use_direct {
            if gpu.direct.as_ref().is_none_or(|(g, _)| *g != texture_generation) {
                let view = &self.texture.as_ref().expect("checked above").view;
                gpu.direct = Some((texture_generation, gpu.bind(device, view)));
            }
            // A big filtered texture left from another effect isn't kept.
            gpu.filtered = None;
        } else {
            // The filtered composite: the effect's own pass, into a
            // texture of the size the effect magnifies to (a frame at a
            // higher resolution reduced to the DS's own first).
            let (width, height) = if gpu.use_high { DS_COMPOSITE } else { (frame.width, frame.height) };
            let size = (width * frame.effect.scale, height * frame.effect.scale);
            if gpu.filtered.as_ref().is_none_or(|f| f.size != size) {
                gpu.filtered = Some(gpu.filtered_texture(device, target_format, size));
                if let Some(high) = &mut gpu.high {
                    high.bound = None;
                }
            }
            if gpu.use_high && gpu.high.is_none() {
                self.texture_generation = self.texture_generation.wrapping_add(1);
                gpu.high = Some(HighRes::new(device, target_format, self.texture_generation));
            }
            let filtered = gpu.filtered.as_mut().expect("just ensured");
            let holds = (frame.revision, frame.effect.id, texture_generation, self.shown_share);
            if filtered.holds != Some(holds) {
                let Some(compiled) = self.compiled.get_mut(frame.effect.id) else {
                    return;
                };
                let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
                    label: Some("ds filter pass"),
                });
                if let Some(high) = &gpu.high {
                    high.reduce(device, &mut encoder, &self.texture.as_ref().expect("checked above").view);
                    compiled.prepare(device, queue, &high.native, high.native_generation);
                }
                {
                    let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                        label: Some("ds filter pass"),
                        color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                            view: &filtered.view,
                            depth_slice: None,
                            resolve_target: None,
                            ops: wgpu::Operations {
                                load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                                store: wgpu::StoreOp::Store,
                            },
                        })],
                        depth_stencil_attachment: None,
                        timestamp_writes: None,
                        occlusion_query_set: None,
                    });
                    compiled.draw(&mut pass);
                }
                queue.submit([encoder.finish()]);
                filtered.holds = Some(holds);
            }
            if let Some(high) = &mut gpu.high {
                let key = (texture_generation, frame.effect.id);
                if high.bound.as_ref().is_none_or(|(g, e, _)| (*g, *e) != key) {
                    let view = &self.texture.as_ref().expect("checked above").view;
                    let mut entries =
                        DsGpu::place_entries(view, &gpu.nearest, &gpu.smooth, &gpu.uniforms).to_vec();
                    entries.push(wgpu::BindGroupEntry {
                        binding: 4,
                        resource: wgpu::BindingResource::TextureView(&filtered.view),
                    });
                    entries.push(wgpu::BindGroupEntry {
                        binding: 5,
                        resource: wgpu::BindingResource::TextureView(&high.native),
                    });
                    let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
                        label: Some("ds high resolution placement bind group"),
                        layout: &high.place_layout,
                        entries: &entries,
                    });
                    high.bound = Some((key.0, key.1, bind_group));
                }
            }
        }

        // The drawn area: the widget's physical rectangle, edges rounded
        // inward to whole pixels so an integer scale lands on the grid.
        // An edge a hair off a whole pixel (logical sizes made from
        // physical ones) is that pixel: rounded inward it would lose a
        // whole pixel, and an integer scale with it (the picture-in-
        // picture dropping a size as it moved).
        let inward = |v: f32, up: bool| {
            if (v - v.round()).abs() < 0.01 {
                v.round()
            } else if up {
                v.ceil()
            } else {
                v.floor()
            }
        };
        let (x0, y0) = (inward(bounds.x * scale, true), inward(bounds.y * scale, true));
        let (x1, y1) = (
            inward((bounds.x + bounds.width) * scale, false),
            inward((bounds.y + bounds.height) * scale, false),
        );
        let (w, h) = ((x1 - x0).max(1.0), (y1 - y0).max(1.0));
        if let Some((index, of)) = ds.area {
            let (aw, ah) = of.whole((w, h), scale);
            ds_layout::remember_game_area(index, aw, ah, of.code());
            ds_layout::remember_pixel_scale(scale);
        }
        let (layout, pane) = present_layout(ds, w, h, scale);
        if ds.game_view {
            // The area and how its panes are laid out, which the Graphics
            // settings lay the screens out in again, at the sizes typed.
            ds_layout::remember_game_pane(pane);
        }

        let mut data = [0f32; 3 * 8 + 4];
        for (i, (screen, m)) in layout.screens.iter().enumerate() {
            let (u0, u1) = match screen {
                ds_layout::Screen::Top => (0.0, 0.5),
                ds_layout::Screen::Bottom => (0.5, 1.0),
            };
            data[i * 8..i * 8 + 8].copy_from_slice(&[m[0], m[1], m[2], m[3], m[4], m[5], u0, u1]);
        }
        data[24..28].copy_from_slice(&[w, h, if ds.smooth { 1.0 } else { 0.0 }, if lcd { 1.0 } else { 0.0 }]);
        queue.write_buffer(&gpu.uniforms, 0, bytemuck::cast_slice(&data));
        gpu.viewport = (x0, y0, w, h);
        gpu.count = layout.screens.len() as u32;

        *ds.published.lock().unwrap() = Some(Published {
            layout,
            scale,
            origin: (x0 - bounds.x * scale, y0 - bounds.y * scale),
        });
        self.ds_active = true;
    }

    fn draw_ds(&self, render_pass: &mut wgpu::RenderPass<'_>) {
        let Some(gpu) = &self.ds else { return };
        let (pipeline, bind_group) = match &gpu.high {
            Some(high) if gpu.use_high => (&high.place, high.bound.as_ref().map(|(_, _, b)| b)),
            _ if gpu.use_direct => (&gpu.pipeline, gpu.direct.as_ref().map(|(_, b)| b)),
            _ => (&gpu.pipeline, gpu.filtered.as_ref().map(|f| &f.bind_group)),
        };
        let Some(bind_group) = bind_group else { return };
        let (x, y, w, h) = gpu.viewport;
        render_pass.set_viewport(x, y, w, h, 0.0, 1.0);
        render_pass.set_pipeline(pipeline);
        render_pass.set_bind_group(0, bind_group, &[]);
        render_pass.draw(0..6, 0..gpu.count);
    }

    /// Draw the framebuffer as a fullscreen triangle into iced's render
    /// pass, using the pipeline for `effect`. The pass viewport is already
    /// set to the widget bounds, so NDC maps onto the widget.
    fn draw(&self, render_pass: &mut wgpu::RenderPass<'_>, effect: &'static Effect) {
        // Built by `ensure` in `prepare`, which iced runs before `draw`.
        let Some(pipeline) = self.compiled.get(effect.id) else {
            return;
        };
        pipeline.draw(render_pass);
    }
}

/// The pass that places a DS frame's screens (`ds_place.wgsl`), drawn by its
/// `fragment` entry point: `fs_main`, or `fs_mixed`, with two textures more.
fn place_pipeline(
    device: &wgpu::Device,
    target: wgpu::TextureFormat,
    fragment: &str,
) -> (wgpu::RenderPipeline, wgpu::BindGroupLayout) {
    let mut entries = vec![
        wgpu::BindGroupLayoutEntry {
            binding: 0,
            visibility: wgpu::ShaderStages::FRAGMENT,
            ty: wgpu::BindingType::Texture {
                sample_type: wgpu::TextureSampleType::Float { filterable: true },
                view_dimension: wgpu::TextureViewDimension::D2,
                multisampled: false,
            },
            count: None,
        },
        wgpu::BindGroupLayoutEntry {
            binding: 1,
            visibility: wgpu::ShaderStages::FRAGMENT,
            ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
            count: None,
        },
        wgpu::BindGroupLayoutEntry {
            binding: 2,
            visibility: wgpu::ShaderStages::FRAGMENT,
            ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
            count: None,
        },
        wgpu::BindGroupLayoutEntry {
            binding: 3,
            visibility: wgpu::ShaderStages::VERTEX | wgpu::ShaderStages::FRAGMENT,
            ty: wgpu::BindingType::Buffer {
                ty: wgpu::BufferBindingType::Uniform,
                has_dynamic_offset: false,
                min_binding_size: None,
            },
            count: None,
        },
    ];
    if fragment == "fs_mixed" {
        entries.extend([4, 5].map(|binding| wgpu::BindGroupLayoutEntry {
            binding,
            ..entries[0]
        }));
    }
    let bind_group_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("ds placement bind group layout"),
        entries: &entries,
    });
    let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("ds placement shader"),
        source: wgpu::ShaderSource::Wgsl(include_str!("ds_place.wgsl").into()),
    });
    let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some("ds placement pipeline layout"),
        bind_group_layouts: &[&bind_group_layout],
        push_constant_ranges: &[],
    });
    let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("ds placement pipeline"),
        layout: Some(&pipeline_layout),
        vertex: wgpu::VertexState {
            module: &module,
            entry_point: Some("vs_main"),
            buffers: &[],
            compilation_options: wgpu::PipelineCompilationOptions::default(),
        },
        fragment: Some(wgpu::FragmentState {
            module: &module,
            entry_point: Some(fragment),
            targets: &[Some(wgpu::ColorTargetState {
                format: target,
                blend: Some(wgpu::BlendState::ALPHA_BLENDING),
                write_mask: wgpu::ColorWrites::ALL,
            })],
            compilation_options: wgpu::PipelineCompilationOptions::default(),
        }),
        primitive: wgpu::PrimitiveState {
            topology: wgpu::PrimitiveTopology::TriangleList,
            ..Default::default()
        },
        depth_stencil: None,
        multisample: wgpu::MultisampleState::default(),
        multiview: None,
        cache: None,
    });
    (pipeline, bind_group_layout)
}

impl HighRes {
    fn new(device: &wgpu::Device, target: wgpu::TextureFormat, native_generation: u64) -> Self {
        let reduce_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("ds reduce bind group layout"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Texture {
                    sample_type: wgpu::TextureSampleType::Float { filterable: false },
                    view_dimension: wgpu::TextureViewDimension::D2,
                    multisampled: false,
                },
                count: None,
            }],
        });
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("ds reduce shader"),
            source: wgpu::ShaderSource::Wgsl(include_str!("ds_reduce.wgsl").into()),
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("ds reduce pipeline layout"),
            bind_group_layouts: &[&reduce_layout],
            push_constant_ranges: &[],
        });
        let reduce = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("ds reduce pipeline"),
            layout: Some(&pipeline_layout),
            vertex: wgpu::VertexState {
                module: &module,
                entry_point: Some("vs_main"),
                buffers: &[],
                compilation_options: wgpu::PipelineCompilationOptions::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: &module,
                entry_point: Some("fs_main"),
                // Written as it is: the alpha isn't an opacity.
                targets: &[Some(wgpu::ColorTargetState {
                    format: target,
                    blend: None,
                    write_mask: wgpu::ColorWrites::ALL,
                })],
                compilation_options: wgpu::PipelineCompilationOptions::default(),
            }),
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            multiview: None,
            cache: None,
        });
        let native = device
            .create_texture(&wgpu::TextureDescriptor {
                label: Some("ds reduced frame"),
                size: wgpu::Extent3d {
                    width: DS_COMPOSITE.0,
                    height: DS_COMPOSITE.1,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: target,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
            })
            .create_view(&wgpu::TextureViewDescriptor::default());
        let (place, place_layout) = place_pipeline(device, target, "fs_mixed");
        Self {
            reduce,
            reduce_layout,
            native,
            native_generation,
            place,
            place_layout,
            bound: None,
        }
    }

    /// Draw `frame` reduced to the DS's own size into [`Self::native`].
    fn reduce(&self, device: &wgpu::Device, encoder: &mut wgpu::CommandEncoder, frame: &wgpu::TextureView) {
        let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("ds reduce bind group"),
            layout: &self.reduce_layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: wgpu::BindingResource::TextureView(frame),
            }],
        });
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("ds reduce pass"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: &self.native,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                    store: wgpu::StoreOp::Store,
                },
            })],
            depth_stencil_attachment: None,
            timestamp_writes: None,
            occlusion_query_set: None,
        });
        pass.set_pipeline(&self.reduce);
        pass.set_bind_group(0, &bind_group, &[]);
        pass.draw(0..3, 0..1);
    }
}

impl DsGpu {
    fn new(device: &wgpu::Device, target: wgpu::TextureFormat) -> Self {
        let (pipeline, bind_group_layout) = place_pipeline(device, target, "fs_main");
        let sampler = |filter| {
            device.create_sampler(&wgpu::SamplerDescriptor {
                label: Some("ds placement sampler"),
                address_mode_u: wgpu::AddressMode::ClampToEdge,
                address_mode_v: wgpu::AddressMode::ClampToEdge,
                mag_filter: filter,
                min_filter: filter,
                ..Default::default()
            })
        };
        let uniforms = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("ds placement uniforms"),
            size: (3 * 8 + 4) * 4,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        Self {
            pipeline,
            bind_group_layout,
            nearest: sampler(wgpu::FilterMode::Nearest),
            smooth: sampler(wgpu::FilterMode::Linear),
            uniforms,
            filtered: None,
            direct: None,
            use_direct: false,
            high: None,
            use_high: false,
            viewport: (0.0, 0.0, 1.0, 1.0),
            count: 0,
        }
    }

    /// A render target for the effect's pass, bound for the placement.
    fn filtered_texture(&self, device: &wgpu::Device, format: wgpu::TextureFormat, size: (u32, u32)) -> Filtered {
        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("ds filtered composite"),
            size: wgpu::Extent3d {
                width: size.0,
                height: size.1,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            // The effects' pipelines are built for the window's format.
            format,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        });
        let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
        let bind_group = self.bind(device, &view);
        Filtered {
            view,
            bind_group,
            size,
            holds: None,
        }
    }

    /// The placement's bind group, sampling `view`.
    fn bind(&self, device: &wgpu::Device, view: &wgpu::TextureView) -> wgpu::BindGroup {
        device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("ds placement bind group"),
            layout: &self.bind_group_layout,
            entries: &Self::place_entries(view, &self.nearest, &self.smooth, &self.uniforms),
        })
    }

    /// What `fs_main` reads, `view` the picture.
    fn place_entries<'a>(
        view: &'a wgpu::TextureView,
        nearest: &'a wgpu::Sampler,
        smooth: &'a wgpu::Sampler,
        uniforms: &'a wgpu::Buffer,
    ) -> [wgpu::BindGroupEntry<'a>; 4] {
        [
            wgpu::BindGroupEntry {
                binding: 0,
                resource: wgpu::BindingResource::TextureView(view),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: wgpu::BindingResource::Sampler(nearest),
            },
            wgpu::BindGroupEntry {
                binding: 2,
                resource: wgpu::BindingResource::Sampler(smooth),
            },
            wgpu::BindGroupEntry {
                binding: 3,
                resource: uniforms.as_entire_binding(),
            },
        ]
    }
}

#[cfg(test)]
mod tests {
    use iced::widget::shader::{Pipeline as _, Primitive as _};

    use super::*;

    /// A GPU for the test, or `None` on a machine without one.
    fn gpu() -> Option<(wgpu::Device, wgpu::Queue)> {
        let instance = wgpu::Instance::default();
        let adapter =
            futures::executor::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions::default())).ok()?;
        futures::executor::block_on(adapter.request_device(&wgpu::DeviceDescriptor::default())).ok()
    }

    /// Draw a DS composite (top screen red, touch screen blue) through
    /// the DS layout pass into an offscreen target and read it back.
    fn draw(params: ds_layout::Params, target: (u32, u32), scale: f32) -> Option<(Vec<[u8; 4]>, Published)> {
        draw_with(params, target, scale, &crate::platform::video::effects::PASSTHROUGH)
    }

    fn draw_with(
        params: ds_layout::Params,
        target: (u32, u32),
        scale: f32,
        effect: &'static Effect,
    ) -> Option<(Vec<[u8; 4]>, Published)> {
        let mut pixels = Vec::with_capacity(512 * 192 * 4);
        for _y in 0..192 {
            for x in 0..512 {
                pixels.extend_from_slice(if x < 256 { &[255, 0, 0, 255] } else { &[0, 0, 255, 255] });
            }
        }
        let frame = Frame {
            pixels: Arc::new(pixels),
            width: 512,
            height: 192,
            revision: 1,
            effect,
            share_screen: None,
        };
        draw_frame(frame, params, target, scale)
    }

    fn draw_frame(
        frame: Frame,
        params: ds_layout::Params,
        target: (u32, u32),
        scale: f32,
    ) -> Option<(Vec<[u8; 4]>, Published)> {
        let (device, queue) = gpu()?;
        let format = wgpu::TextureFormat::Rgba8Unorm;
        let published = Arc::new(Mutex::new(None));
        let primitive = Primitive {
            frame,
            ds: Some(DsPresent {
                params,
                smooth: false,
                published: published.clone(),
                game_view: false,
                area: None,
                joint: None,
                stacked: None,
                extra: 0.0,
            }),
        };
        let mut pipeline = Pipeline::new(&device, &queue, format);
        // The widget covers the whole target, in logical pixels.
        let bounds = Rectangle::new(
            iced::Point::ORIGIN,
            iced::Size::new(target.0 as f32 / scale, target.1 as f32 / scale),
        );
        let viewport = Viewport::with_physical_size(iced::Size::new(target.0, target.1), scale);
        primitive.prepare(&mut pipeline, &device, &queue, &bounds, &viewport);
        assert!(pipeline.ds_active);

        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: None,
            size: wgpu::Extent3d {
                width: target.0,
                height: target.1,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        let view = texture.create_view(&Default::default());
        let row = (target.0 * 4).div_ceil(256) * 256;
        let buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: None,
            size: (row * target.1) as u64,
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        let mut encoder = device.create_command_encoder(&Default::default());
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: None,
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
            });
            assert!(primitive.draw(&pipeline, &mut pass));
        }
        encoder.copy_texture_to_buffer(
            wgpu::TexelCopyTextureInfo {
                texture: &texture,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            wgpu::TexelCopyBufferInfo {
                buffer: &buffer,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(row),
                    rows_per_image: Some(target.1),
                },
            },
            wgpu::Extent3d {
                width: target.0,
                height: target.1,
                depth_or_array_layers: 1,
            },
        );
        queue.submit([encoder.finish()]);
        buffer.slice(..).map_async(wgpu::MapMode::Read, |_| {});
        device
            .poll(wgpu::PollType::Wait {
                submission_index: None,
                timeout: None,
            })
            .unwrap();
        let data = buffer.slice(..).get_mapped_range();
        let mut out = Vec::new();
        for y in 0..target.1 {
            for x in 0..target.0 {
                let o = (y * row + x * 4) as usize;
                out.push([data[o], data[o + 1], data[o + 2], data[o + 3]]);
            }
        }
        let published = published.lock().unwrap().clone().unwrap();
        Some((out, published))
    }

    fn params() -> ds_layout::Params {
        ds_layout::Params {
            custom: None,
            layout: ds_layout::LayoutType::Natural,
            rotation: ds_layout::Rotation::Deg0,
            sizing: ds_layout::Sizing::Even,
            gap: 0,
            integer: true,
            swap: false,
            aspect_top: ds_layout::Aspect::Native,
            aspect_bottom: ds_layout::Aspect::Native,
            placement: None,
            hybrid: false,
        }
    }

    const RED: [u8; 4] = [255, 0, 0, 255];
    const BLUE: [u8; 4] = [0, 0, 255, 255];
    const BLACK: [u8; 4] = [0, 0, 0, 255];

    /// Integer scaling at a 125% display scale: the screens land on whole
    /// physical pixels at a whole multiple (2x of 256x192 in 600x900).
    #[test]
    fn integer_scaling_is_whole_physical_pixels() {
        let Some((px, published)) = draw(params(), (600, 900), 1.25) else {
            eprintln!("no GPU; skipped");
            return;
        };
        let at = |x: u32, y: u32| px[(y * 600 + x) as usize];
        // 512 wide centered: x 44..556; 768 tall: y 66..834, top half red.
        assert_eq!(at(43, 200), BLACK);
        assert_eq!(at(44, 66), RED);
        assert_eq!(at(555, 449), RED);
        assert_eq!(at(555, 450), BLUE);
        assert_eq!(at(556, 450), BLACK);
        assert_eq!(at(300, 833), BLUE);
        assert_eq!(at(300, 834), BLACK);
        // The stylus: a logical point on the touch screen's top-left.
        let p = published.to_layout((45.0 / 1.25, 451.0 / 1.25));
        assert_eq!(published.layout.touch(p, false), Some((0, 0)));
    }

    /// A 2x filter renders into its own texture first; the layout places
    /// that the same way.
    #[test]
    fn a_magnifying_filter_goes_through_its_own_pass() {
        let Some((px, _)) = draw_with(params(), (600, 900), 1.0, &crate::platform::video::effects::hqx::HQ2X) else {
            eprintln!("no GPU; skipped");
            return;
        };
        let at = |x: u32, y: u32| px[(y * 600 + x) as usize];
        assert_eq!(at(300, 200), RED);
        assert_eq!(at(300, 700), BLUE);
        assert_eq!(at(10, 450), BLACK);
    }

    /// The LCD filter draws lines between the DS's pixels and leaves their
    /// middles as they are; where there is no room for a grid the picture
    /// isn't darkened.
    #[test]
    fn the_lcd_filter_draws_a_grid() {
        const LINE: [u8; 4] = [204, 0, 0, 255];
        for (scale, row) in [
            (1u32, vec![RED, RED]),
            (2, vec![LINE, RED, LINE, RED]),
            (3, vec![LINE, RED, LINE, LINE, RED, LINE]),
            (4, vec![LINE, RED, RED, LINE]),
        ] {
            let target = (256 * scale, 384 * scale);
            let lcd = &crate::platform::video::effects::lcd::LCD;
            let Some((px, _)) = draw_with(params(), target, 1.0, lcd) else {
                eprintln!("no GPU; skipped");
                return;
            };
            let at = |x: u32, y: u32| px[(y * target.0 + x) as usize];
            // Through a pixel's middle, across and down.
            let mid = scale / 2;
            for (i, want) in (0u32..).zip(row) {
                assert_eq!(at(i, mid), want, "{scale}x, across {i}");
                assert_eq!(at(mid, i), want, "{scale}x, down {i}");
            }
        }
    }

    /// A frame at a higher resolution takes every filter: where it is
    /// plain DS pixels it looks as the DS's own frame does with it, and
    /// finer detail (3D) stays as it was drawn, the LCD's grid over it.
    #[test]
    fn filters_apply_to_high_resolution_frames() {
        use crate::platform::video::effects;
        // Slopes, boxes and noise-like dots, in four colors.
        let color = |x: u32, y: u32| -> [u8; 4] {
            match (x * 3 + y * 5) % 41 {
                0..=3 => [255, 255, 255, 255],
                4..=9 => [40, 90, 200, 255],
                _ if (x / 7 + y / 5) % 2 == 0 => [200, 60, 30, 255],
                _ => [10, 20, 30, 255],
            }
        };
        const N: u32 = 2;
        // The one DS pixel with finer detail in it, on the top screen.
        const FINE: (u32, u32) = (100, 80);
        let frame = |n: u32, fine: bool, effect: &'static Effect| {
            let mut pixels = Vec::new();
            for y in 0..192 * n {
                for x in 0..512 * n {
                    let c = if fine && (x, y) == (FINE.0 * n + 1, FINE.1 * n + 1) {
                        [0, 255, 0, 255]
                    } else {
                        color(x / n, y / n)
                    };
                    pixels.extend_from_slice(&c);
                }
            }
            Frame {
                pixels: Arc::new(pixels),
                width: 512 * n,
                height: 192 * n,
                revision: 1,
                effect,
                share_screen: None,
            }
        };
        let target = (256 * N, 384 * N);
        let shot = |f: Frame| draw_frame(f, params(), target, 1.0).map(|(px, _)| px);
        let Some(plain) = shot(frame(N, true, &effects::PASSTHROUGH)) else {
            eprintln!("no GPU; skipped");
            return;
        };
        assert_eq!(plain[((FINE.1 * N + 1) * target.0 + FINE.0 * N + 1) as usize], [0, 255, 0, 255]);
        for &effect in effects::EFFECTS {
            let native = shot(frame(1, false, effect)).unwrap();
            assert!(shot(frame(N, false, effect)).unwrap() == native, "{}: plain pixels", effect.id);
            if effect.id == effects::PASSTHROUGH.id {
                continue;
            }
            assert!(native != shot(frame(1, false, &effects::PASSTHROUGH)).unwrap(), "{}: does nothing", effect.id);
            if effect.id == effects::lcd::LCD.id {
                continue;
            }
            let fine = shot(frame(N, true, effect)).unwrap();
            for (i, px) in fine.iter().enumerate() {
                let (x, y) = (i as u32 % target.0 / N, i as u32 / target.0 / N);
                let near = x.abs_diff(FINE.0) <= 1 && y.abs_diff(FINE.1) <= 1;
                let want = if near { plain[i] } else { native[i] };
                assert_eq!(*px, want, "{}: DS pixel {x}, {y}", effect.id);
            }
        }
    }

    /// 90° with a gap: the touch screen on the left, rotated.
    #[test]
    fn rotation_and_gap_place_the_screens() {
        let Some((px, _)) = draw(
            ds_layout::Params {
                rotation: ds_layout::Rotation::Deg90,
                gap: 8,
                ..params()
            },
            (400, 256),
            1.0,
        ) else {
            eprintln!("no GPU; skipped");
            return;
        };
        let at = |x: u32, y: u32| px[(y * 400 + x) as usize];
        // 192 + 8 + 192 = 392 wide, centered: x 4..196 blue, 204..396 red.
        assert_eq!(at(10, 128), BLUE);
        assert_eq!(at(200, 128), BLACK);
        assert_eq!(at(390, 128), RED);
    }

    /// Consoles one over the other each cover the whole area, so it is
    /// the area as drawn; their panes are packed in it, the margin kept
    /// above and below (a strip kept under the stack is outside it).
    #[test]
    fn top_of_two_covers_the_whole_area() {
        for scale in [1.0f32, 1.25, 2.0] {
            let area = (600.0, 900.0);
            assert_eq!(AreaOf::TopOfTwo.whole(area, scale), area);
            let p = params();
            let panes = AreaOf::TopOfTwo.panes(area, scale, p, 0.0);
            assert_eq!(panes, ds_layout::stacked_panes(600.0, 900.0, p, SPLIT_MARGIN * scale, 0.0));
            let ds = |console| DsPresent {
                params: p,
                smooth: false,
                published: Arc::new(Mutex::new(None)),
                game_view: false,
                area: None,
                joint: None,
                stacked: Some(console),
                extra: 0.0,
            };
            let (_, a0, _, a1) = ds_layout::bounds(&present_layout(&ds(0), 600.0, 900.0, scale).0);
            let (_, b0, _, b1) = ds_layout::bounds(&present_layout(&ds(1), 600.0, 900.0, scale).0);
            assert_eq!(a1, b0);
            assert!(a0 >= SPLIT_MARGIN * scale && b1 <= 900.0 - SPLIT_MARGIN * scale, "{a0} {b1}");
        }
    }

    /// The "no frame yet" placeholder isn't the two-screen composite, so
    /// even with a DS layout asked for it is drawn whole, stretched over
    /// the widget: a pane over the whole game area paints all of it black.
    #[test]
    fn the_placeholder_is_stretched_over_the_whole_pane() {
        let ds = DsPresent {
            params: params(),
            smooth: false,
            published: Default::default(),
            game_view: false,
            area: None,
            joint: None,
            stacked: Some(1),
            extra: 0.0,
        };
        let black = Primitive {
            frame: Frame::black(),
            ds: Some(ds.clone()),
        };
        assert!(black.ds().is_none());
        let composite = Primitive {
            frame: Frame {
                pixels: Arc::new(vec![0; 512 * 192 * 4]),
                width: 512,
                height: 192,
                revision: 1,
                effect: &crate::platform::video::effects::PASSTHROUGH,
                share_screen: None,
            },
            ds: Some(ds),
        };
        assert!(composite.ds().is_some());
    }
}
