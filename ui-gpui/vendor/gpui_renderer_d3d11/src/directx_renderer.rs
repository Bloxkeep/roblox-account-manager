use std::{
    ops::Range,
    slice,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};

use anyhow::{Context, Result};
use gpui::{
    AtlasTextureId, AtlasTextureKind, AtlasTile, DevicePixels, TileId, GpuSpecs, MonochromeSprite, PaintOwn, PaintSurface, PaintedPath, PathCurve,
    PathPaint, PathTile, PlatformAtlas, PolychromeSprite, PrimitiveBatch, Quad, Scene, Shadow,
    Size, SubpixelSprite, Underline, WindowBackgroundAppearance, quad_depth, quad_depth_scale,
};
use gpui_util::ResultExt;
// (Bloxkeep: render_to_image is not only for tests.)
use windows::Win32::Graphics::Direct3D11::{
    D3D11_ASYNC_GETDATA_DONOTFLUSH, D3D11_CPU_ACCESS_READ, D3D11_MAP_READ, D3D11_MAPPED_SUBRESOURCE, D3D11_QUERY_DATA_TIMESTAMP_DISJOINT, D3D11_QUERY_DESC,
    D3D11_QUERY_TIMESTAMP, D3D11_QUERY_TIMESTAMP_DISJOINT, D3D11_USAGE_STAGING, ID3D11Query,
};
#[cfg(debug_assertions)]
use windows::Win32::Graphics::Direct3D11::{D3D11_RLDO_DETAIL, ID3D11Debug};
use windows::{
    Win32::{
        Foundation::HWND,
        Graphics::{
            Direct3D::{D3D_PRIMITIVE_TOPOLOGY, D3D_PRIMITIVE_TOPOLOGY_TRIANGLESTRIP},
            Direct3D11::{
                D3D11_BIND_CONSTANT_BUFFER, D3D11_BOX, D3D11_BIND_DEPTH_STENCIL, D3D11_BIND_RENDER_TARGET, D3D11_BIND_SHADER_RESOURCE, D3D11_RESOURCE_MISC_GENERATE_MIPS,
                D3D11_BLEND_DESC, D3D11_BLEND_INV_SRC_ALPHA, D3D11_BLEND_INV_SRC1_COLOR,
                D3D11_BLEND_ONE, D3D11_BLEND_OP_ADD, D3D11_BLEND_SRC_ALPHA, D3D11_BLEND_SRC1_COLOR,
                D3D11_BLEND_ZERO, D3D11_BUFFER_DESC, D3D11_CLEAR_DEPTH,
                D3D11_COLOR_WRITE_ENABLE_ALL, D3D11_COLOR_WRITE_ENABLE_ALPHA,
                D3D11_COMPARISON_ALWAYS, D3D11_COMPARISON_GREATER, D3D11_CPU_ACCESS_WRITE,
                D3D11_CULL_NONE, D3D11_DEFAULT_STENCIL_READ_MASK, D3D11_DEFAULT_STENCIL_WRITE_MASK,
                D3D11_DEPTH_STENCIL_DESC, D3D11_DEPTH_STENCILOP_DESC, D3D11_DEPTH_WRITE_MASK,
                D3D11_DEPTH_WRITE_MASK_ALL, D3D11_DEPTH_WRITE_MASK_ZERO, D3D11_FILL_SOLID,
                D3D11_FILTER_MIN_MAG_MIP_LINEAR, D3D11_FLOAT32_MAX, D3D11_MAP_WRITE_DISCARD,
                D3D11_RASTERIZER_DESC, D3D11_RESOURCE_MISC_BUFFER_STRUCTURED, D3D11_SAMPLER_DESC,
                D3D11_STENCIL_OP_KEEP, D3D11_TEXTURE_ADDRESS_CLAMP, D3D11_TEXTURE2D_DESC,
                D3D11_USAGE_DEFAULT, D3D11_USAGE_DYNAMIC, D3D11_VIEWPORT, ID3D11BlendState,
                ID3D11Buffer, ID3D11DepthStencilState, ID3D11DepthStencilView, ID3D11Device,
                ID3D11DeviceContext, ID3D11DeviceContext1, ID3D11PixelShader,
                ID3D11RenderTargetView, ID3D11SamplerState, ID3D11ShaderResourceView,
                ID3D11Texture2D, ID3D11VertexShader, ID3DUserDefinedAnnotation,
            },
            DirectComposition::{
                DCompositionCreateDevice, IDCompositionDevice, IDCompositionTarget,
                IDCompositionVisual,
            },
            Dxgi::{
                Common::{
                    DXGI_ALPHA_MODE_IGNORE, DXGI_ALPHA_MODE_PREMULTIPLIED, DXGI_FORMAT,
                    DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_FORMAT_D32_FLOAT, DXGI_SAMPLE_DESC,
                },
                DXGI_ADAPTER_FLAG_SOFTWARE, DXGI_PRESENT, DXGI_SCALING_NONE, DXGI_SCALING_STRETCH,
                DXGI_SWAP_CHAIN_DESC1, DXGI_SWAP_CHAIN_FLAG, DXGI_SWAP_EFFECT_FLIP_SEQUENTIAL,
                DXGI_USAGE_RENDER_TARGET_OUTPUT, IDXGIAdapter1, IDXGIDevice, IDXGIFactory6,
                IDXGIKeyedMutex, IDXGISwapChain1,
            },
        },
    },
    core::{HSTRING, Interface},
};

use crate::FontRenderingParams;
use crate::directx_atlas::DirectXAtlas;
use crate::directx_devices::{DirectXDevices, try_to_recover_from_device_lost};
use crate::directx_renderer::shader_resources::{ShaderModule, ShaderStage, shader_bytes};

const RENDER_TARGET_FORMAT: DXGI_FORMAT = DXGI_FORMAT_B8G8R8A8_UNORM;
const MAX_INSTANCE_BUFFER_SIZE: usize = 256 * 1024 * 1024;

/// Renders GPUI scenes into a window using Direct3D 11.
pub struct D3D11Renderer {
    hwnd: HWND,
    atlas: Arc<DirectXAtlas>,
    devices: Option<DirectXRendererDevices>,
    resources: Option<DirectXResources>,
    globals: DirectXGlobalElements,
    pipelines: DirectXRenderPipelines,
    direct_composition: Option<DirectComposition>,
    font_rendering_params: FontRenderingParams,
    invalidate_devices: Arc<AtomicBool>,

    width: u32,
    height: u32,

    /// Whether we want to skip drwaing due to device lost events.
    ///
    /// In that case we want to discard the first frame that we draw as we got reset in the middle of a frame
    /// meaning we lost all the allocated gpu textures and scene resources.
    skip_draws: bool,

    /// (Bloxkeep) Textures another device fills, painted as surfaces (Window::paint_shared_texture), by their shared
    /// handle: opened on this device once, copied each frame into a texture of our own that is drawn.
    shared: std::collections::HashMap<isize, SharedTexture>,
    /// The liquids' and the drops' pipelines (Window::paint_liquid, paint_drop), each made at the first one, and the
    /// liquids' pictures on the card, by the picture's number.
    liquid: Option<LiquidPipeline<LiquidInstance>>,
    drop: Option<PipelineState<DropInstance>>,
    living: Option<LiquidPipeline<LivingInstance>>,
    living_clock: Option<CardClock>,
    mix: Option<LiquidPipeline<MixInstance>>,
    mix_ways: Option<StructuredBuffer<[f32; 2]>>,
    /// What is behind a drop of glass (see `copy_behind`), kept only while there is one.
    behind: Option<BehindTexture>,
    liquid_pictures: std::collections::HashMap<u64, LiquidTexture>,
    /// Where this frame's surfaces start in the polychrome sprite buffer (they are drawn as sprites after the scene's).
    surface_base: usize,
}

/// A texture another device fills (see `shared`).
struct SharedTexture {
    opened: ID3D11Texture2D,
    mutex: IDXGIKeyedMutex,
    copy: ID3D11Texture2D,
    view: Option<ID3D11ShaderResourceView>,
    /// Painted in the frame being drawn (the others are let go after it).
    used: bool,
}

/// (Bloxkeep) How long the card takes over one draw: its own clock read before and after, one draw at a time.
struct CardClock {
    steady: ID3D11Query,
    before: ID3D11Query,
    after: ID3D11Query,
    asked: bool,
    /// Begun in the frame being drawn.
    open: bool,
    /// Asked to begin in the frame being drawn: what is not timed from its first draw is not timed at all.
    met: bool,
}

impl CardClock {
    fn new(device: &ID3D11Device) -> Option<Self> {
        let query = |kind| {
            let mut q = None;
            unsafe { device.CreateQuery(&D3D11_QUERY_DESC { Query: kind, MiscFlags: 0 }, Some(&mut q)) }.ok()?;
            q
        };
        Some(CardClock { steady: query(D3D11_QUERY_TIMESTAMP_DISJOINT)?, before: query(D3D11_QUERY_TIMESTAMP)?, after: query(D3D11_QUERY_TIMESTAMP)?, asked: false, open: false, met: false })
    }

    /// What is timed begins (if nothing timed before waits to be read): the first of a frame's draws that make one scene.
    fn begin(&mut self, context: &ID3D11DeviceContext) {
        if std::mem::replace(&mut self.met, true) {
            return;
        }
        if let Some(took) = self.read(context) {
            gpui::note_living_took(took);
        }
        if !self.asked && !self.open {
            self.open = true;
            unsafe {
                context.Begin(&self.steady);
                context.End(&self.before);
            }
        }
    }

    /// One of those draws is done; the last to say so is the end.
    fn done(&self, context: &ID3D11DeviceContext) {
        if self.open {
            unsafe { context.End(&self.after) };
        }
    }

    /// The frame is drawn.
    fn close(&mut self, context: &ID3D11DeviceContext) {
        self.met = false;
        if std::mem::take(&mut self.open) {
            unsafe { context.End(&self.steady) };
            self.asked = true;
        }
    }

    /// The last timed draw's microseconds, once the card has got to it (nothing waits for it).
    fn read(&mut self, context: &ID3D11DeviceContext) -> Option<u64> {
        if !self.asked {
            return None;
        }
        fn answer<T: Default>(context: &ID3D11DeviceContext, q: &ID3D11Query) -> Option<T> {
            let mut v = T::default();
            // (Not ready is S_FALSE, which is a success: 0 is written only when it is.)
            let got = unsafe { (windows::core::Interface::vtable(context).GetData)(windows::core::Interface::as_raw(context), windows::core::Interface::as_raw(q), &mut v as *mut T as *mut _, size_of::<T>() as u32, D3D11_ASYNC_GETDATA_DONOTFLUSH.0 as u32) };
            (got.0 == 0).then_some(v)
        }
        let steady: D3D11_QUERY_DATA_TIMESTAMP_DISJOINT = answer(context, &self.steady)?;
        let (from, to): (u64, u64) = (answer(context, &self.before)?, answer(context, &self.after)?);
        self.asked = false;
        (!steady.Disjoint.as_bool() && steady.Frequency > 0 && to >= from).then(|| (to - from) * 1_000_000 / steady.Frequency)
    }
}

/// Draws pictures behind ribbed glass with a liquid over them (shaders.hlsl › liquid_fragment).
struct LiquidPipeline<T> {
    state: PipelineState<T>,
    sampler: Option<ID3D11SamplerState>,
}

/// A liquid's picture on the card, with its smaller sizes (the glass blurs with them).
struct LiquidTexture {
    view: Option<ID3D11ShaderResourceView>,
    /// Painted in the frame being drawn (the others are let go after it).
    used: bool,
}

/// What was drawn before a drop of glass, around it, with its smaller sizes (the glass blurs with them).
struct BehindTexture {
    texture: ID3D11Texture2D,
    view: Option<ID3D11ShaderResourceView>,
    width: u32,
    height: u32,
    /// Painted in the frame being drawn (else it is let go after it).
    used: bool,
}

/// Where a copy of what is behind lies: its corner in the window and how much of the texture it fills, in pixels.
#[derive(Clone, Copy, Default)]
#[repr(C)]
struct BehindAt {
    at: [f32; 2],
    size: [f32; 2],
    texture: [f32; 2],
    pad: [f32; 2],
}

/// shaders.hlsl › Liquid.
#[repr(C)]
struct LiquidInstance {
    bounds: gpui::Bounds<gpui::ScaledPixels>,
    content_mask: gpui::PaintMask,
    corner_radii: gpui::Corners<gpui::ScaledPixels>,
    look: gpui::LiquidLook,
}

/// shaders.hlsl › Drop.
#[repr(C)]
struct DropInstance {
    bounds: gpui::Bounds<gpui::ScaledPixels>,
    content_mask: gpui::PaintMask,
    look: gpui::DropLook,
    behind: BehindAt,
}

/// shaders.hlsl › Living.
#[repr(C)]
struct LivingInstance {
    bounds: gpui::Bounds<gpui::ScaledPixels>,
    content_mask: gpui::PaintMask,
    corner_radii: gpui::Corners<gpui::ScaledPixels>,
    look: gpui::LivingLook,
}

/// shaders.hlsl › Mix.
#[repr(C)]
struct MixInstance {
    bounds: gpui::Bounds<gpui::ScaledPixels>,
    content_mask: gpui::PaintMask,
    from_at: [f32; 4],
    to_at: [f32; 4],
    from_cut: [f32; 4],
    to_cut: [f32; 4],
    along: f32,
    opacity: f32,
    share: f32,
    flush: u32,
    net_unit: [f32; 2],
    net_at: [f32; 4],
    net_size: [f32; 2],
    pivot: [f32; 2],
    turn: [f32; 2],
    wind: gpui::WindAt,
}

/// Direct3D objects
#[derive(Clone)]
pub(crate) struct DirectXRendererDevices {
    pub(crate) adapter: IDXGIAdapter1,
    pub(crate) dxgi_factory: IDXGIFactory6,
    pub(crate) device: ID3D11Device,
    pub(crate) device_context: ID3D11DeviceContext,
    device_context1: Option<ID3D11DeviceContext1>,
    dxgi_device: Option<IDXGIDevice>,
    annotation: Option<ID3DUserDefinedAnnotation>,
}

struct DirectXResources {
    // Direct3D rendering objects
    swap_chain: IDXGISwapChain1,
    render_target: Option<ID3D11Texture2D>,
    render_target_view: Option<ID3D11RenderTargetView>,
    depth_stencil_texture: ID3D11Texture2D,
    depth_stencil_view: Option<ID3D11DepthStencilView>,

    // Cached viewport
    viewport: D3D11_VIEWPORT,
}

struct DirectXRenderPipelines {
    shadow_pipeline: PipelineState<Shadow>,
    quad_pipeline: PipelineState<Quad>,
    opaque_quad_pipeline: OpaqueQuadPipeline,
    path_tile_pipeline: PipelineState<PathTile>,
    path_curves: StructuredBuffer<PathCurve>,
    path_paints: StructuredBuffer<PathPaint>,
    underline_pipeline: PipelineState<Underline>,
    mono_sprites: PipelineState<MonochromeSprite>,
    subpixel_sprites: PipelineState<SubpixelSprite>,
    poly_sprites: PipelineState<PolychromeSprite>,
}

struct DirectXGlobalElements {
    global_params_buffer: Option<ID3D11Buffer>,
    batch_params_buffer: Option<ID3D11Buffer>,
    sampler: Option<ID3D11SamplerState>,
}

/// Whether a drop lets through what its own window has drawn behind it (smoked glass, 2, leaves that to Windows).
fn sees_behind(look: &gpui::DropLook) -> bool {
    look.glass > 0. && !(1.5..2.5).contains(&look.glass)
}

fn is_glass(s: &PaintSurface) -> bool {
    matches!(&s.own, Some(PaintOwn::Drop(look)) if sees_behind(look))
}

struct Annotation<'a>(&'a ID3DUserDefinedAnnotation);

impl<'a> Annotation<'a> {
    fn new(annotation: &'a ID3DUserDefinedAnnotation, label: HSTRING) -> Self {
        unsafe { annotation.BeginEvent(&label) };
        Self(annotation)
    }
}

impl Drop for Annotation<'_> {
    fn drop(&mut self) {
        unsafe { self.0.EndEvent() };
    }
}

struct DirectComposition {
    comp_device: IDCompositionDevice,
    comp_target: IDCompositionTarget,
    comp_visual: IDCompositionVisual,
}

impl DirectXRendererDevices {
    pub(crate) fn new(
        directx_devices: &DirectXDevices,
        disable_direct_composition: bool,
    ) -> Result<Self> {
        let DirectXDevices {
            adapter,
            dxgi_factory,
            device,
            device_context,
        } = directx_devices;
        let dxgi_device = if disable_direct_composition {
            None
        } else {
            Some(device.cast().context("Creating DXGI device")?)
        };
        let annotation = device_context.cast().ok();
        let device_context1 = device_context.cast().ok();

        Ok(Self {
            adapter: adapter.clone(),
            dxgi_factory: dxgi_factory.clone(),
            device: device.clone(),
            device_context: device_context.clone(),
            device_context1,
            dxgi_device,
            annotation,
        })
    }
}

impl D3D11Renderer {
    pub(crate) fn new(
        hwnd: HWND,
        directx_devices: &DirectXDevices,
        disable_direct_composition: bool,
        font_rendering_params: FontRenderingParams,
        invalidate_devices: Arc<AtomicBool>,
    ) -> Result<Self> {
        if disable_direct_composition {
            log::info!("Direct Composition is disabled.");
        }

        let devices = DirectXRendererDevices::new(directx_devices, disable_direct_composition)
            .context("Creating DirectX devices")?;
        let atlas = Arc::new(DirectXAtlas::new(&devices.device, &devices.device_context));

        let resources = DirectXResources::new(&devices, 1, 1, hwnd, disable_direct_composition)
            .context("Creating DirectX resources")?;
        let globals = DirectXGlobalElements::new(&devices.device)
            .context("Creating DirectX global elements")?;
        let pipelines = DirectXRenderPipelines::new(&devices.device)
            .context("Creating DirectX render pipelines")?;

        let direct_composition = if disable_direct_composition {
            None
        } else {
            let composition = DirectComposition::new(devices.dxgi_device.as_ref().unwrap(), hwnd)
                .context("Creating DirectComposition")?;
            composition
                .set_swap_chain(&resources.swap_chain)
                .context("Setting swap chain for DirectComposition")?;
            Some(composition)
        };

        Ok(Self {
            hwnd,
            atlas,
            devices: Some(devices),
            resources: Some(resources),
            globals,
            pipelines,
            direct_composition,
            font_rendering_params,
            invalidate_devices,
            width: 1,
            height: 1,
            skip_draws: false,
            shared: std::collections::HashMap::new(),
            surface_base: 0,
            liquid: None,
            living: None,
            mix: None,
            mix_ways: None,
            drop: None,
            behind: None,
            liquid_pictures: Default::default(),
            living_clock: None,
        })
    }

    /// Returns the atlas used to store sprites for this renderer.
    pub fn sprite_atlas(&self) -> Arc<dyn PlatformAtlas> {
        self.atlas.clone()
    }

    fn pre_draw(&self, clear_color: &[f32; 4], depth_scale: f32) -> Result<()> {
        let resources = self.resources.as_ref().expect("resources missing");
        let device_context = &self
            .devices
            .as_ref()
            .expect("devices missing")
            .device_context;
        let FontRenderingParams {
            gamma_ratios,
            grayscale_enhanced_contrast,
            subpixel_enhanced_contrast,
            is_bgr,
        } = self.font_rendering_params;
        update_buffer(
            device_context,
            self.globals.global_params_buffer.as_ref().unwrap(),
            &[GlobalParams {
                gamma_ratios,
                viewport_size: [resources.viewport.Width, resources.viewport.Height],
                grayscale_enhanced_contrast,
                subpixel_enhanced_contrast,
                is_bgr: is_bgr as u32,
                depth_scale,
                _pad: [0; 2],
            }],
        )?;
        unsafe {
            device_context.ClearRenderTargetView(
                resources
                    .render_target_view
                    .as_ref()
                    .context("missing render target view")?,
                clear_color,
            );
            device_context.ClearDepthStencilView(
                resources
                    .depth_stencil_view
                    .as_ref()
                    .context("missing depth stencil view")?,
                D3D11_CLEAR_DEPTH.0,
                0.0,
                0,
            );
            device_context.OMSetRenderTargets(
                Some(slice::from_ref(&resources.render_target_view)),
                resources.depth_stencil_view.as_ref(),
            );
            device_context.RSSetViewports(Some(slice::from_ref(&resources.viewport)));
            device_context
                .VSSetConstantBuffers(0, Some(slice::from_ref(&self.globals.global_params_buffer)));
            device_context
                .VSSetConstantBuffers(1, Some(slice::from_ref(&self.globals.batch_params_buffer)));
            device_context
                .PSSetConstantBuffers(0, Some(slice::from_ref(&self.globals.global_params_buffer)));
        }
        Ok(())
    }

    fn discard_depth_buffer(&self) -> Option<()> {
        let context1 = self.devices.as_ref()?.device_context1.as_ref()?;
        let depth_stencil_view = self.resources.as_ref()?.depth_stencil_view.as_ref()?;
        unsafe { context1.DiscardView(depth_stencil_view) };
        Some(())
    }

    #[inline]
    fn present(&mut self) -> Result<()> {
        let result = unsafe {
            self.resources
                .as_ref()
                .expect("resources missing")
                .swap_chain
                .Present(0, DXGI_PRESENT(0))
        };
        result.ok().context("Presenting swap chain failed")
    }

    pub(crate) fn handle_device_lost(&mut self, directx_devices: &DirectXDevices) -> Result<()> {
        try_to_recover_from_device_lost(|| {
            self.handle_device_lost_impl(directx_devices)
                .context("D3D11Renderer handling device lost")
        })
    }

    fn handle_device_lost_impl(&mut self, directx_devices: &DirectXDevices) -> Result<()> {
        let disable_direct_composition = self.direct_composition.is_none();

        unsafe {
            #[cfg(debug_assertions)]
            if let Some(devices) = &self.devices {
                report_live_objects(&devices.device)
                    .context("Failed to report live objects after device lost")
                    .log_err();
            }

            self.resources.take();
            // (Opened on the lost device: opened again on the new one.)
            self.shared.clear();
            self.liquid = None;
            self.living = None;
            self.living_clock = None;
            self.mix = None;
            self.mix_ways = None;
            self.drop = None;
            self.behind = None;
            self.liquid_pictures.clear();
            if let Some(devices) = &self.devices {
                devices.device_context.OMSetRenderTargets(None, None);
                devices.device_context.ClearState();
                devices.device_context.Flush();
                #[cfg(debug_assertions)]
                report_live_objects(&devices.device)
                    .context("Failed to report live objects after device lost")
                    .log_err();
            }

            self.direct_composition.take();
            self.devices.take();
        }

        let devices = DirectXRendererDevices::new(directx_devices, disable_direct_composition)
            .context("Recreating DirectX devices")?;
        let resources = DirectXResources::new(
            &devices,
            self.width,
            self.height,
            self.hwnd,
            disable_direct_composition,
        )
        .context("Creating DirectX resources")?;
        let globals = DirectXGlobalElements::new(&devices.device)
            .context("Creating DirectXGlobalElements")?;
        let pipelines = DirectXRenderPipelines::new(&devices.device)
            .context("Creating DirectXRenderPipelines")?;

        let direct_composition = if disable_direct_composition {
            None
        } else {
            let composition =
                DirectComposition::new(devices.dxgi_device.as_ref().unwrap(), self.hwnd)?;
            composition.set_swap_chain(&resources.swap_chain)?;
            Some(composition)
        };

        self.atlas
            .handle_device_lost(&devices.device, &devices.device_context);

        unsafe {
            devices.device_context.OMSetRenderTargets(
                Some(slice::from_ref(&resources.render_target_view)),
                resources.depth_stencil_view.as_ref(),
            );
        }
        self.devices = Some(devices);
        self.resources = Some(resources);
        self.globals = globals;
        self.pipelines = pipelines;
        self.direct_composition = direct_composition;
        self.skip_draws = true;
        Ok(())
    }

    /// Renders and presents a scene unless drawing is paused after device recovery.
    pub fn draw(
        &mut self,
        scene: &Scene,
        background_appearance: WindowBackgroundAppearance,
    ) -> Result<()> {
        if self.skip_draws {
            // skip drawing this frame, we just recovered from a device lost event
            // and so likely do not have the textures anymore that are required for drawing
            return Ok(());
        }
        self.render(scene, background_appearance)?;
        self.present()
    }

    /// Clear the render target for `background_appearance` and encode every
    /// primitive batch of `scene` into it, without presenting. Shared by
    /// [`draw`](Self::draw) (which then presents) and
    /// [`render_to_image`](Self::render_to_image) (which reads the target back
    /// instead), so the two cannot drift.
    fn render(
        &mut self,
        scene: &Scene,
        background_appearance: WindowBackgroundAppearance,
    ) -> Result<()> {
        let depth_scale = quad_depth_scale(scene.quads.len());
        self.pre_draw(
            &match background_appearance {
                WindowBackgroundAppearance::Opaque => [1.0f32; 4],
                _ => [0.0f32; 4],
            },
            depth_scale,
        )?;
        self.upload_scene_buffers(scene)?;

        let annotation = self
            .devices
            .as_ref()
            .and_then(|devices| devices.annotation.clone())
            .filter(|annotation| unsafe { annotation.GetStatus().as_bool() });

        // (Bloxkeep) The opaque quads over a glass must not be there yet when what is behind it is copied: they are drawn
        // after it. Each stop is how many quads come before a glass.
        let mut glass_stops: Vec<usize> = Vec::new();
        if scene.surfaces.iter().any(is_glass) {
            let mut quads = 0;
            for batch in scene.batches() {
                match batch {
                    PrimitiveBatch::Quads(range) => quads += range.len(),
                    PrimitiveBatch::Surfaces(range) if scene.surfaces[range.clone()].iter().any(is_glass) => glass_stops.push(quads),
                    _ => {}
                }
            }
        }
        let mut glass_passed = 0;

        if !scene.quads.is_empty() {
            let _annotation = annotation.as_ref().map(|annotation| {
                Annotation::new(
                    annotation,
                    HSTRING::from(format!("opaque quads ({})", scene.quads.len())),
                )
            });
            self.draw_opaque_quads(0, glass_stops.first().copied().unwrap_or(scene.quads.len()))?;
        }

        let mut quad_cursor: u32 = 0;
        let mut path_tile_cursor = 0;
        for batch in scene.batches() {
            let _annotation = annotation
                .as_ref()
                .map(|annotation| Annotation::new(annotation, HSTRING::from(batch.label())));

            // Quad shaders assign each quad its own depth.
            // In every other batch type, the depth is fixed to the position of the quad cursor.
            if matches!(&batch, PrimitiveBatch::Quads(_)) {
                self.set_viewport_depth_range(0.0, 1.0)?;
            } else {
                let depth = quad_depth(quad_cursor, depth_scale);
                self.set_viewport_depth_range(depth, depth)?;
            }

            match batch {
                PrimitiveBatch::Shadows(range) => self.draw_shadows(range.start, range.len()),
                PrimitiveBatch::Quads(range) => {
                    quad_cursor += range.len() as u32;
                    self.draw_quads(range.start, range.len())
                }
                PrimitiveBatch::Paths(range) => {
                    let tiles_start = path_tile_cursor;
                    path_tile_cursor += scene.paths[range]
                        .iter()
                        .map(PaintedPath::tile_count)
                        .sum::<usize>();
                    self.draw_paths(tiles_start..path_tile_cursor)
                }
                PrimitiveBatch::Underlines(range) => self.draw_underlines(range.start, range.len()),
                PrimitiveBatch::MonochromeSprites { texture_id, range } => {
                    self.draw_monochrome_sprites(texture_id, range.start, range.len())
                }
                PrimitiveBatch::SubpixelSprites { texture_id, range } => {
                    self.draw_subpixel_sprites(texture_id, range.start, range.len())
                }
                PrimitiveBatch::PolychromeSprites { texture_id, range } => {
                    self.draw_polychrome_sprites(texture_id, range.start, range.len())
                }
                PrimitiveBatch::Surfaces(range) => {
                    let surfaces = &scene.surfaces[range.clone()];
                    let glass = !glass_stops.is_empty() && surfaces.iter().any(is_glass);
                    self.draw_surfaces(range.start, surfaces).and_then(|()| {
                        if !glass {
                            return Ok(());
                        }
                        let from = glass_stops[glass_passed];
                        glass_passed += 1;
                        let to = glass_stops.get(glass_passed).copied().unwrap_or(scene.quads.len());
                        self.set_viewport_depth_range(0.0, 1.0)?;
                        self.draw_opaque_quads(from, to - from)
                    })
                }
                // Native views are only composited on macOS.
                PrimitiveBatch::NativeViews(_) => Ok(()),
            }
            .with_context(|| {
                format!(
                    "scene too large:\
                    {} paths, {} shadows, {} quads, {} underlines, {} mono, {} subpixel, {} poly, {} surfaces",
                    scene.paths.len(),
                    scene.shadows.len(),
                    scene.quads.len(),
                    scene.underlines.len(),
                    scene.monochrome_sprites.len(),
                    scene.subpixel_sprites.len(),
                    scene.polychrome_sprites.len(),
                    scene.surfaces.len(),
                )
            })?;
        }
        self.finish_surfaces();
        self.discard_depth_buffer();
        Ok(())
    }

    /// Render `scene` to an offscreen CPU image **without presenting** so
    /// the window need never be shown or visible (the macOS headless path
    /// goes through MetalRenderer; this is the Windows analogue). Draws into
    /// the existing render target, copies it into a `D3D11_USAGE_STAGING`
    /// texture, maps it, and converts BGRA to RGBA.
    // (Bloxkeep: not only for tests: the shots' harness renders a window this way.)
    pub fn render_to_image(
        &mut self,
        scene: &Scene,
        background_appearance: WindowBackgroundAppearance,
    ) -> Result<image::RgbaImage> {
        // A pending device-lost recovery (`skip_draws`) leaves the atlas holding
        // tile references from the previous device; drawing before the forced
        // re-render rebuilds them panics in `DirectXAtlasTextures::texture`.
        anyhow::ensure!(
            !self.skip_draws,
            "render_to_image unavailable while recovering from a lost device"
        );
        self.render(scene, background_appearance)?;

        let devices = self.devices.as_ref().context("devices missing")?;
        let device = &devices.device;
        let context = &devices.device_context;
        let resources = self.resources.as_ref().context("resources missing")?;
        let render_target = resources
            .render_target
            .as_ref()
            .context("render target missing")?;

        // A CPU-readable copy of the render target.
        let mut desc = D3D11_TEXTURE2D_DESC::default();
        unsafe { render_target.GetDesc(&mut desc) };
        let width = desc.Width;
        let height = desc.Height;
        let staging_desc = D3D11_TEXTURE2D_DESC {
            Usage: D3D11_USAGE_STAGING,
            BindFlags: 0,
            CPUAccessFlags: D3D11_CPU_ACCESS_READ.0 as u32,
            MiscFlags: 0,
            MipLevels: 1,
            ArraySize: 1,
            SampleDesc: DXGI_SAMPLE_DESC {
                Count: 1,
                Quality: 0,
            },
            ..desc
        };
        let mut staging: Option<ID3D11Texture2D> = None;
        unsafe { device.CreateTexture2D(&staging_desc, None, Some(&mut staging))? };
        let staging = staging.context("creating staging texture")?;
        unsafe { context.CopyResource(&staging, render_target) };

        let mut mapped = D3D11_MAPPED_SUBRESOURCE::default();
        unsafe { context.Map(&staging, 0, D3D11_MAP_READ, 0, Some(&mut mapped))? };
        let row_bytes = (width as usize) * 4;
        let mut pixels = vec![0u8; row_bytes * height as usize];
        // SAFETY: `Map` succeeded, so `pData` points at `RowPitch * height`
        // readable bytes for as long as the mapping is held, and `RowPitch >=
        // row_bytes` (it only ever adds trailing padding). `pixels` is sized
        // `row_bytes * height`, so every copy stays in bounds on both sides,
        // and the regions cannot overlap (`pixels` is a fresh allocation).
        unsafe {
            let src = mapped.pData as *const u8;
            for row in 0..height as usize {
                let s = src.add(row * mapped.RowPitch as usize);
                let d = pixels.as_mut_ptr().add(row * row_bytes);
                std::ptr::copy_nonoverlapping(s, d, row_bytes);
            }
            context.Unmap(&staging, 0);
        }
        // The render target is BGRA; image::RgbaImage expects RGBA.
        for px in pixels.chunks_exact_mut(4) {
            px.swap(0, 2);
        }
        image::RgbaImage::from_raw(width, height, pixels)
            .context("Failed to build RgbaImage from staging readback")
    }

    fn set_viewport_depth_range(&self, minimum_depth: f32, maximum_depth: f32) -> Result<()> {
        let devices = self.devices.as_ref().context("devices missing")?;
        let resources = self.resources.as_ref().context("resources missing")?;
        // Equal endpoints collapse every shader depth to the same value.
        let viewport = D3D11_VIEWPORT {
            MinDepth: minimum_depth,
            MaxDepth: maximum_depth,
            ..resources.viewport
        };
        unsafe {
            devices
                .device_context
                .RSSetViewports(Some(slice::from_ref(&viewport)))
        };
        Ok(())
    }

    fn draw_opaque_quads(&self, first: usize, quad_count: usize) -> Result<()> {
        let devices = self.devices.as_ref().context("devices missing")?;
        self.pipelines.opaque_quad_pipeline.draw(
            &devices.device_context,
            &self.pipelines.quad_pipeline,
            self.globals
                .batch_params_buffer
                .as_ref()
                .context("batch params buffer missing")?,
            first as u32,
            quad_count as u32,
        )
    }

    /// Resizes the render target, requesting device recovery if the resize fails.
    pub fn resize(&mut self, new_size: Size<DevicePixels>) {
        if let Err(error) = self.try_resize(new_size) {
            log::error!("Failed to resize renderer, invalidating devices: {error}");
            // The vsync thread must recreate the devices because the window lost its render target.
            self.invalidate_devices.store(true, Ordering::Release);
        }
    }

    fn try_resize(&mut self, new_size: Size<DevicePixels>) -> Result<()> {
        let width = new_size.width.0.max(1) as u32;
        let height = new_size.height.0.max(1) as u32;
        if self.width == width && self.height == height {
            return Ok(());
        }
        self.width = width;
        self.height = height;

        // Clear the render target before resizing
        let devices = self.devices.as_ref().context("devices missing")?;
        unsafe { devices.device_context.OMSetRenderTargets(None, None) };
        let resources = self.resources.as_mut().context("resources missing")?;
        resources.render_target.take();
        resources.render_target_view.take();

        // Resizing the swap chain requires a call to the underlying DXGI adapter, which can return the device removed error.
        // The app might have moved to a monitor that's attached to a different graphics device.
        // When a graphics device is removed or reset, the desktop resolution often changes, resulting in a window size change.
        // But here we just return the error, because we are handling device lost scenarios elsewhere.
        unsafe {
            resources
                .swap_chain
                .ResizeBuffers(
                    BUFFER_COUNT as u32,
                    width,
                    height,
                    RENDER_TARGET_FORMAT,
                    DXGI_SWAP_CHAIN_FLAG(0),
                )
                .context("Failed to resize swap chain")?;
        }

        resources.recreate_resources(devices, width, height)?;

        unsafe {
            devices.device_context.OMSetRenderTargets(
                Some(slice::from_ref(&resources.render_target_view)),
                resources.depth_stencil_view.as_ref(),
            );
        }

        Ok(())
    }

    fn upload_scene_buffers(&mut self, scene: &Scene) -> Result<()> {
        let devices = self.devices.as_ref().context("devices missing")?;

        if !scene.shadows.is_empty() {
            self.pipelines.shadow_pipeline.update_buffer(
                &devices.device,
                &devices.device_context,
                &scene.shadows,
            )?;
        }

        if !scene.quads.is_empty() {
            self.pipelines.quad_pipeline.update_buffer(
                &devices.device,
                &devices.device_context,
                &scene.quads,
            )?;
        }

        if !scene.paths.is_empty() {
            let mut paints = Vec::with_capacity(scene.paths.len());
            let mut curves = Vec::new();
            let mut tiles = Vec::new();
            for path in &scene.paths {
                path.append_to(&mut paints, &mut curves, &mut tiles);
            }

            self.pipelines.path_tile_pipeline.update_buffer(
                &devices.device,
                &devices.device_context,
                &tiles,
            )?;
            self.pipelines
                .path_curves
                .write(&devices.device, &devices.device_context, &curves)?;
            self.pipelines
                .path_paints
                .write(&devices.device, &devices.device_context, &paints)?;
            let buffers = [
                self.pipelines.path_curves.view.clone(),
                self.pipelines.path_paints.view.clone(),
            ];
            unsafe {
                devices
                    .device_context
                    .VSSetShaderResources(2, Some(&buffers));
                devices
                    .device_context
                    .PSSetShaderResources(2, Some(&buffers));
            }
        }

        if !scene.underlines.is_empty() {
            self.pipelines.underline_pipeline.update_buffer(
                &devices.device,
                &devices.device_context,
                &scene.underlines,
            )?;
        }

        if !scene.monochrome_sprites.is_empty() {
            self.pipelines.mono_sprites.update_buffer(
                &devices.device,
                &devices.device_context,
                &scene.monochrome_sprites,
            )?;
        }

        if !scene.subpixel_sprites.is_empty() {
            self.pipelines.subpixel_sprites.update_buffer(
                &devices.device,
                &devices.device_context,
                &scene.subpixel_sprites,
            )?;
        }

        // (Bloxkeep) Surfaces (shared textures) are drawn by the polychrome sprite pipeline: one sprite each, after
        // the scene's own, its tile the whole texture.
        self.surface_base = scene.polychrome_sprites.len();
        if scene.surfaces.is_empty() {
            if !scene.polychrome_sprites.is_empty() {
                self.pipelines.poly_sprites.update_buffer(
                    &devices.device,
                    &devices.device_context,
                    &scene.polychrome_sprites,
                )?;
            }
        } else {
            let mut sprites = Vec::with_capacity(scene.polychrome_sprites.len() + scene.surfaces.len());
            sprites.extend_from_slice(&scene.polychrome_sprites);
            sprites.extend(scene.surfaces.iter().map(|s| PolychromeSprite {
                order: s.order,
                turn: 0.,
                tile: AtlasTile {
                    texture_id: AtlasTextureId { index: 0, kind: AtlasTextureKind::Polychrome },
                    tile_id: TileId(0),
                    padding: 0,
                    bounds: s.tile,
                },
                grayscale: false.into(),
                opacity: 1.,
                bounds: s.bounds,
                content_mask: s.content_mask.clone(),
                corner_radii: s.corner_radii,
                cut: [0., 0., s.tile.size.width.0 as f32, s.tile.size.height.0 as f32],
                pixelated: false.into(),
                pad: 0,
            }));
            self.pipelines.poly_sprites.update_buffer(&devices.device, &devices.device_context, &sprites)?;
        }

        Ok(())
    }

    fn draw_shadows(&mut self, start: usize, len: usize) -> Result<()> {
        if len == 0 {
            return Ok(());
        }
        let devices = self.devices.as_ref().context("devices missing")?;
        self.pipelines.shadow_pipeline.draw_range(
            &devices.device_context,
            self.globals
                .batch_params_buffer
                .as_ref()
                .context("batch params buffer missing")?,
            start as u32,
            len as u32,
        )
    }

    fn draw_quads(&mut self, start: usize, len: usize) -> Result<()> {
        if len == 0 {
            return Ok(());
        }
        let devices = self.devices.as_ref().context("devices missing")?;
        self.pipelines.quad_pipeline.draw_range(
            &devices.device_context,
            self.globals
                .batch_params_buffer
                .as_ref()
                .context("batch params buffer missing")?,
            start as u32,
            len as u32,
        )
    }

    fn draw_paths(&mut self, tile_range: Range<usize>) -> Result<()> {
        if tile_range.is_empty() {
            return Ok(());
        }
        let devices = self.devices.as_ref().context("devices missing")?;
        self.pipelines.path_tile_pipeline.draw_range(
            &devices.device_context,
            self.globals
                .batch_params_buffer
                .as_ref()
                .context("batch params buffer missing")?,
            tile_range.start as u32,
            tile_range.len() as u32,
        )
    }

    fn draw_underlines(&mut self, start: usize, len: usize) -> Result<()> {
        if len == 0 {
            return Ok(());
        }
        let devices = self.devices.as_ref().context("devices missing")?;
        self.pipelines.underline_pipeline.draw_range(
            &devices.device_context,
            self.globals
                .batch_params_buffer
                .as_ref()
                .context("batch params buffer missing")?,
            start as u32,
            len as u32,
        )
    }

    fn draw_monochrome_sprites(
        &mut self,
        texture_id: AtlasTextureId,
        start: usize,
        len: usize,
    ) -> Result<()> {
        if len == 0 {
            return Ok(());
        }
        let devices = self.devices.as_ref().context("devices missing")?;
        let Some(texture_view) = self.atlas.get_texture_view(texture_id) else {
            return Ok(());
        };
        self.pipelines.mono_sprites.draw_range_with_texture(
            &devices.device_context,
            &texture_view,
            self.globals
                .batch_params_buffer
                .as_ref()
                .context("batch params buffer missing")?,
            slice::from_ref(&self.globals.sampler),
            start as u32,
            len as u32,
        )
    }

    fn draw_subpixel_sprites(
        &mut self,
        texture_id: AtlasTextureId,
        start: usize,
        len: usize,
    ) -> Result<()> {
        if len == 0 {
            return Ok(());
        }
        let devices = self.devices.as_ref().context("devices missing")?;
        let Some(texture_view) = self.atlas.get_texture_view(texture_id) else {
            return Ok(());
        };
        self.pipelines.subpixel_sprites.draw_range_with_texture(
            &devices.device_context,
            &texture_view,
            self.globals
                .batch_params_buffer
                .as_ref()
                .context("batch params buffer missing")?,
            slice::from_ref(&self.globals.sampler),
            start as u32,
            len as u32,
        )
    }

    fn draw_polychrome_sprites(
        &mut self,
        texture_id: AtlasTextureId,
        start: usize,
        len: usize,
    ) -> Result<()> {
        if len == 0 {
            return Ok(());
        }
        let devices = self.devices.as_ref().context("devices missing")?;
        let Some(texture_view) = self.atlas.get_texture_view(texture_id) else {
            return Ok(());
        };
        self.pipelines.poly_sprites.draw_range_with_texture(
            &devices.device_context,
            &texture_view,
            self.globals
                .batch_params_buffer
                .as_ref()
                .context("batch params buffer missing")?,
            slice::from_ref(&self.globals.sampler),
            start as u32,
            len as u32,
        )
    }

    /// (Bloxkeep) Shared textures (Window::paint_shared_texture): each opened on this device the first time, its
    /// latest content copied under its keyed mutex into a texture of our own (left as it was when the filler holds it
    /// this moment), drawn as a sprite. Those not painted this frame are let go after it (see `finish_surfaces`).
    fn draw_surfaces(&mut self, first: usize, surfaces: &[PaintSurface]) -> Result<()> {
        for (i, s) in surfaces.iter().enumerate() {
            match &s.own {
                Some(PaintOwn::Liquid { picture, look }) => {
                    self.draw_liquid(s, picture, look)?;
                    continue;
                }
                Some(PaintOwn::Drop(look)) => {
                    self.draw_drop(s, look)?;
                    continue;
                }
                Some(PaintOwn::Living { picture, look, map }) => {
                    self.draw_living(s, picture, look, *map)?;
                    continue;
                }
                Some(PaintOwn::Mix(look)) => {
                    self.draw_mix(s, look)?;
                    continue;
                }
                None => {}
            }
            let devices = self.devices.as_ref().context("devices missing")?;
            let (handle, w, h) = s.shared_texture;
            if handle == 0 || w == 0 || h == 0 {
                continue;
            }
            if !self.shared.contains_key(&handle) {
                let mut opened: Option<ID3D11Texture2D> = None;
                if let Err(e) = unsafe { devices.device.OpenSharedResource(windows::Win32::Foundation::HANDLE(handle as _), &mut opened) } {
                    log::warn!("opening a shared texture: {e}");
                    continue;
                }
                let Some(opened) = opened else { continue };
                let mutex: IDXGIKeyedMutex = opened.cast()?;
                let mut desc = D3D11_TEXTURE2D_DESC::default();
                unsafe { opened.GetDesc(&mut desc) };
                desc.BindFlags = D3D11_BIND_SHADER_RESOURCE.0 as u32;
                desc.MiscFlags = 0;
                desc.CPUAccessFlags = 0;
                desc.Usage = D3D11_USAGE_DEFAULT;
                let mut copy = None;
                unsafe { devices.device.CreateTexture2D(&desc, None, Some(&mut copy)) }?;
                let copy = copy.context("no texture for a shared one")?;
                let mut view = None;
                unsafe { devices.device.CreateShaderResourceView(&copy, None, Some(&mut view)) }?;
                self.shared.insert(handle, SharedTexture { opened, mutex, copy, view, used: false });
            }
            let Some(t) = self.shared.get_mut(&handle) else { continue };
            t.used = true;
            // (0 ms: never wait on the filler; a frame it holds keeps the copy it had.)
            // (Exactly S_OK: windows-rs reads WAIT_TIMEOUT, a positive HRESULT, as success.)
            let held = unsafe { (windows::core::Interface::vtable(&t.mutex).AcquireSync)(windows::core::Interface::as_raw(&t.mutex), 0, 0) }
                == windows::Win32::Foundation::S_OK;
            if held {
                unsafe {
                    devices.device_context.CopyResource(&t.copy, &t.opened);
                    let _ = t.mutex.ReleaseSync(0);
                }
            }
            let view = [t.view.clone()];
            self.pipelines.poly_sprites.draw_range_with_texture(
                &devices.device_context,
                &view,
                self.globals
                    .batch_params_buffer
                    .as_ref()
                    .context("batch params buffer missing")?,
                slice::from_ref(&self.globals.sampler),
                (self.surface_base + first + i) as u32,
                1,
            )?;
        }
        Ok(())
    }

    /// (Bloxkeep) A liquid (Window::paint_liquid): its picture put on the card the first time, then drawn by its own
    /// shader.
    fn draw_liquid(&mut self, s: &PaintSurface, picture: &gpui::LiquidPicture, look: &gpui::LiquidLook) -> Result<()> {
        let devices = self.devices.as_ref().context("devices missing")?;
        if self.liquid.is_none() {
            self.liquid = Some(LiquidPipeline {
                state: PipelineState::new(&devices.device, "liquid_pipeline", ShaderModule::Liquid, 1, create_blend_state(&devices.device)?)?,
                sampler: create_liquid_sampler(&devices.device)?,
            });
        }
        if !self.liquid_pictures.contains_key(&picture.id) {
            let view = create_liquid_texture(devices, picture)?;
            self.liquid_pictures.insert(picture.id, LiquidTexture { view, used: false });
        }
        let (Some(pipeline), Some(texture)) = (self.liquid.as_mut(), self.liquid_pictures.get_mut(&picture.id)) else {
            return Ok(());
        };
        texture.used = true;
        let instance = LiquidInstance {
            bounds: s.bounds,
            content_mask: s.content_mask.clone(),
            corner_radii: s.corner_radii,
            look: *look,
        };
        pipeline.state.update_buffer(&devices.device, &devices.device_context, slice::from_ref(&instance))?;
        pipeline.state.draw_range_with_texture(
            &devices.device_context,
            slice::from_ref(&texture.view),
            self.globals
                .batch_params_buffer
                .as_ref()
                .context("batch params buffer missing")?,
            slice::from_ref(&pipeline.sampler),
            0,
            1,
        )
    }

    /// (Bloxkeep) A pill on its way out of its place (Window::paint_drop).
    fn draw_drop(&mut self, s: &PaintSurface, look: &gpui::DropLook) -> Result<()> {
        let mut look = *look;
        let sees = sees_behind(&look);
        let behind = if sees { self.copy_behind(&look).log_err().flatten() } else { None };
        if sees && behind.is_none() {
            if look.glass > 2.5 {
                return Ok(());
            }
            look.glass = 0.;
        }
        let devices = self.devices.as_ref().context("devices missing")?;
        if self.drop.is_none() {
            self.drop = Some(PipelineState::new(&devices.device, "drop_pipeline", ShaderModule::Drop, 1, create_blend_state(&devices.device)?)?);
        }
        let Some(pipeline) = self.drop.as_mut() else { return Ok(()) };
        let instance = DropInstance { bounds: s.bounds, content_mask: s.content_mask.clone(), look, behind: behind.unwrap_or_default() };
        pipeline.update_buffer(&devices.device, &devices.device_context, slice::from_ref(&instance))?;
        let view = [self.behind.as_ref().and_then(|b| b.view.clone())];
        pipeline.draw_range_with_texture(
            &devices.device_context,
            &view,
            self.globals
                .batch_params_buffer
                .as_ref()
                .context("batch params buffer missing")?,
            slice::from_ref(&self.globals.sampler),
            0,
            1,
        )
    }

    /// (Bloxkeep) A living scene (Window::paint_living), its picture kept on the card as a liquid's is.
    fn draw_living(&mut self, s: &PaintSurface, picture: &gpui::LiquidPicture, look: &gpui::LivingLook, map: Option<AtlasTextureId>) -> Result<()> {
        let devices = self.devices.as_ref().context("devices missing")?;
        if self.living.is_none() {
            self.living = Some(LiquidPipeline {
                state: PipelineState::new(&devices.device, "living_pipeline", ShaderModule::Living, 1, create_blend_state(&devices.device)?)?,
                sampler: create_liquid_sampler(&devices.device)?,
            });
        }
        if !self.liquid_pictures.contains_key(&picture.id) {
            let view = create_liquid_texture(devices, picture)?;
            self.liquid_pictures.insert(picture.id, LiquidTexture { view, used: false });
        }
        let (Some(pipeline), Some(texture)) = (self.living.as_mut(), self.liquid_pictures.get_mut(&picture.id)) else {
            return Ok(());
        };
        texture.used = true;
        let instance = LivingInstance { bounds: s.bounds, content_mask: s.content_mask.clone(), corner_radii: s.corner_radii, look: *look };
        pipeline.state.update_buffer(&devices.device, &devices.device_context, slice::from_ref(&instance))?;
        // (The map of its wind, where the mixed pictures' second is. Gone, the shader reads nothing there: no wind.)
        let map = map.and_then(|id| self.atlas.get_texture_view(id)).and_then(|v| v[0].clone());
        unsafe { devices.device_context.PSSetShaderResources(4, Some(slice::from_ref(&map))) };
        // (Only the whole scene is timed, not its frosted cuts.)
        let context: &ID3D11DeviceContext = &devices.device_context;
        let timed = look.soft < 0.5;
        if timed {
            if self.living_clock.is_none() {
                self.living_clock = CardClock::new(&devices.device);
            }
            if let Some(clock) = self.living_clock.as_mut() {
                clock.begin(context);
            }
        }
        let drawn = pipeline.state.draw_range_with_texture(
            &devices.device_context,
            slice::from_ref(&texture.view),
            self.globals.batch_params_buffer.as_ref().context("batch params buffer missing")?,
            slice::from_ref(&pipeline.sampler),
            0,
            1,
        );
        if let Some(clock) = self.living_clock.as_ref().filter(|_| timed) {
            clock.done(context);
        }
        unsafe { devices.device_context.PSSetShaderResources(4, Some(&[None])) };
        drawn
    }

    /// (Bloxkeep) Two pictures as one (Window::paint_mixed): the first in slot 0, the second in slot 4, the ways in 5
    /// (2 and 3 hold the paths' curves and paints for the whole frame).
    fn draw_mix(&mut self, s: &PaintSurface, look: &gpui::MixLook) -> Result<()> {
        let devices = self.devices.as_ref().context("devices missing")?;
        if self.mix.is_none() {
            self.mix = Some(LiquidPipeline {
                state: PipelineState::new(&devices.device, "mix_pipeline", ShaderModule::Mix, 1, create_blend_state(&devices.device)?)?,
                sampler: create_liquid_sampler(&devices.device)?,
            });
        }
        let view = |id: Option<AtlasTextureId>| id.and_then(|id| self.atlas.get_texture_view(id)).and_then(|v| v[0].clone());
        let (from, to) = (view(look.from), view(look.to));
        // (A picture whose texture is gone is drawn as nothing: the other goes on alone.)
        let there = |held: bool, cut: [f32; 4]| if held { cut } else { [0.; 4] };
        let shown = s.bounds.intersect(&s.content_mask.bounds);
        let (sin, cos) = look.turn.sin_cos();
        let instances: Vec<MixInstance> = look
            .pieces
            .iter()
            .filter_map(|p| {
                let (from_cut, to_cut) = (there(from.is_some(), p.from_cut), there(to.is_some(), p.to_cut));
                // (Only as large as the piece itself: the pixels round it have nothing to mix.)
                let (mut x0, mut y0, mut x1, mut y1) = (f32::MAX, f32::MAX, f32::MIN, f32::MIN);
                for (at, cut) in [(p.from_at, from_cut), (p.to_at, to_cut)] {
                    if cut[2] > 0. {
                        (x0, y0, x1, y1) = (x0.min(at[0]), y0.min(at[1]), x1.max(at[0] + at[2]), y1.max(at[1] + at[3]));
                    }
                }
                if x1 <= x0 {
                    return None;
                }
                // (Room for what the wind takes past its box.)
                if let Some(w) = &look.wind {
                    let room = 34. * w.strength.max(1.) * w.at[2] / w.size[0].max(1.);
                    (x0, y0, x1, y1) = (x0 - room, y0 - room, x1 + room, y1 + room);
                }
                if look.turn != 0. {
                    // (The box round it, turned.)
                    let [px, py] = look.pivot;
                    let ends = [(x0, y0), (x1, y0), (x0, y1), (x1, y1)].map(|(x, y)| (px + (x - px) * cos - (y - py) * sin, py + (x - px) * sin + (y - py) * cos));
                    let least = |f: fn(&(f32, f32)) -> f32| ends.iter().map(f).fold(f32::MAX, f32::min);
                    let most = |f: fn(&(f32, f32)) -> f32| ends.iter().map(f).fold(f32::MIN, f32::max);
                    (x0, y0, x1, y1) = (least(|p| p.0), least(|p| p.1), most(|p| p.0), most(|p| p.1));
                }
                let bounds = gpui::Bounds::from_corners(
                    gpui::point(gpui::ScaledPixels(x0.floor()), gpui::ScaledPixels(y0.floor())),
                    gpui::point(gpui::ScaledPixels(x1.ceil()), gpui::ScaledPixels(y1.ceil())),
                )
                .intersect(&shown);
                (bounds.size.width.0 > 0. && bounds.size.height.0 > 0.).then(|| MixInstance {
                    bounds,
                    content_mask: s.content_mask.clone(),
                    from_at: p.from_at,
                    to_at: p.to_at,
                    from_cut,
                    to_cut,
                    along: look.along,
                    opacity: look.opacity,
                    share: p.share.unwrap_or(look.along),
                    flush: p.flush,
                    net_unit: look.net.as_ref().map_or([0.; 2], |n| n.unit),
                    net_at: look.net.as_ref().map_or([0.; 4], |n| n.at),
                    net_size: look.net.as_ref().map_or([0.; 2], |n| [n.cols as f32, n.rows as f32]),
                    pivot: look.pivot,
                    turn: [sin, cos],
                    wind: look.wind.filter(|_| to.is_some()).unwrap_or_default(),
                })
            })
            .collect();
        let Some(pipeline) = self.mix.as_mut() else { return Ok(()) };
        if instances.is_empty() {
            return Ok(());
        }
        pipeline.state.update_buffer(&devices.device, &devices.device_context, &instances)?;
        if let Some(net) = &look.net {
            if self.mix_ways.is_none() {
                self.mix_ways = Some(StructuredBuffer::new(&devices.device, "mix_ways", 1024)?);
            }
            let Some(ways) = self.mix_ways.as_mut() else { return Ok(()) };
            ways.write(&devices.device, &devices.device_context, &net.ways)?;
            unsafe { devices.device_context.PSSetShaderResources(5, Some(slice::from_ref(&ways.view))) };
        }
        unsafe { devices.device_context.PSSetShaderResources(4, Some(slice::from_ref(&to))) };
        // (A painting in the wind is timed with the water that comes after it.)
        let context: &ID3D11DeviceContext = &devices.device_context;
        if look.wind.is_some() {
            if self.living_clock.is_none() {
                self.living_clock = CardClock::new(&devices.device);
            }
            if let Some(clock) = self.living_clock.as_mut() {
                clock.begin(context);
            }
        }
        let drawn = pipeline.state.draw_range_with_texture(
            &devices.device_context,
            slice::from_ref(&from),
            self.globals.batch_params_buffer.as_ref().context("batch params buffer missing")?,
            slice::from_ref(&pipeline.sampler),
            0,
            instances.len() as u32,
        );
        if let Some(clock) = self.living_clock.as_ref().filter(|_| look.wind.is_some()) {
            clock.done(context);
        }
        unsafe { devices.device_context.PSSetShaderResources(4, Some(&[None])) };
        drawn
    }

    /// (Bloxkeep) What this frame has drawn so far around a drop of glass, copied for it to look through. None: nothing of
    /// it is in the window.
    fn copy_behind(&mut self, look: &gpui::DropLook) -> Result<Option<BehindAt>> {
        let devices = self.devices.as_ref().context("devices missing")?;
        let target = self.resources.as_ref().and_then(|r| r.render_target.as_ref()).context("render target missing")?;
        let k = 1. / look.unit;
        // As far as its edge bends and its body blurs, and a few pixels of the smallest size used. On a grid of its own
        // pixels, so that they stay where they are in the window while the drop moves.
        const GRID: f32 = 16.;
        let reach = 30. * k + GRID;
        let (mut from, mut to) = ([0f32; 2], [0f32; 2]);
        for (i, most) in [(0, self.width as f32), (1, self.height as f32)] {
            let (mut a, mut b) = (look.at[i] - look.half_size[i], look.at[i] + look.half_size[i]);
            if look.neck >= 0.01 {
                a = a.min(look.rest_at[i] - look.rest_half[i]);
                b = b.max(look.rest_at[i] + look.rest_half[i]);
            }
            if look.strand_half > 0. {
                a = a.min(if i == 0 { look.strand_x - look.strand_half - look.strand_round } else { 0. });
                b = b.max(if i == 0 { look.strand_x + look.strand_half + look.strand_round } else { look.strand_end[1] });
            }
            from[i] = (((a * k - reach) / GRID).floor() * GRID).clamp(0., most);
            to[i] = (((b * k + reach) / GRID).ceil() * GRID).clamp(0., most);
        }
        let (w, h) = ((to[0] - from[0]) as u32, (to[1] - from[1]) as u32);
        if w == 0 || h == 0 {
            return Ok(None);
        }
        let room = self.behind.as_ref().map_or((0, 0), |b| (b.width, b.height));
        if room.0 < w || room.1 < h {
            // (In steps: a form that opens doesn't take a new one each frame.)
            let (width, height) = (w.next_multiple_of(256).max(room.0), h.next_multiple_of(256).max(room.1));
            self.behind = None;
            let desc = D3D11_TEXTURE2D_DESC {
                Width: width,
                Height: height,
                MipLevels: 5,
                ArraySize: 1,
                Format: RENDER_TARGET_FORMAT,
                SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
                Usage: D3D11_USAGE_DEFAULT,
                BindFlags: (D3D11_BIND_SHADER_RESOURCE.0 | D3D11_BIND_RENDER_TARGET.0) as u32,
                CPUAccessFlags: 0,
                MiscFlags: D3D11_RESOURCE_MISC_GENERATE_MIPS.0 as u32,
            };
            let mut texture = None;
            unsafe { devices.device.CreateTexture2D(&desc, None, Some(&mut texture)) }?;
            let texture = texture.context("no texture for what is behind")?;
            let mut view = None;
            unsafe { devices.device.CreateShaderResourceView(&texture, None, Some(&mut view)) }?;
            self.behind = Some(BehindTexture { texture, view, width, height, used: false });
        }
        let Some(b) = self.behind.as_mut() else { return Ok(None) };
        b.used = true;
        let part = D3D11_BOX { left: from[0] as u32, top: from[1] as u32, front: 0, right: to[0] as u32, bottom: to[1] as u32, back: 1 };
        unsafe {
            devices.device_context.CopySubresourceRegion(&b.texture, 0, 0, 0, 0, target, 0, Some(&part));
            if let Some(view) = &b.view {
                devices.device_context.GenerateMips(view);
            }
        }
        Ok(Some(BehindAt { at: from, size: [w as f32, h as f32], texture: [b.width as f32, b.height as f32], pad: [0.; 2] }))
    }

    /// (Bloxkeep) After a frame: shared textures it didn't paint are let go (their filler may have made new ones).
    fn finish_surfaces(&mut self) {
        if let (Some(clock), Some(devices)) = (self.living_clock.as_mut(), self.devices.as_ref()) {
            clock.close(&devices.device_context);
        }
        if !self.liquid_pictures.is_empty() {
            self.liquid_pictures.retain(|_, t| std::mem::take(&mut t.used));
        }
        if self.behind.as_mut().is_some_and(|b| !std::mem::take(&mut b.used)) {
            self.behind = None;
        }
        if self.shared.is_empty() {
            return;
        }
        self.shared.retain(|_, t| std::mem::take(&mut t.used));
    }

    /// Returns the specifications of the GPU used by this renderer.
    pub fn gpu_specs(&self) -> Result<GpuSpecs> {
        let devices = self.devices.as_ref().context("devices missing")?;
        let desc = unsafe { devices.adapter.GetDesc1() }?;
        let is_software_emulated = (desc.Flags & DXGI_ADAPTER_FLAG_SOFTWARE.0 as u32) != 0;
        let device_name = String::from_utf16_lossy(&desc.Description)
            .trim_matches(char::from(0))
            .to_string();
        let driver_name = match desc.VendorId {
            0x10DE => "NVIDIA Corporation".to_string(),
            0x1002 => "AMD Corporation".to_string(),
            0x8086 => "Intel Corporation".to_string(),
            id => format!("Unknown Vendor (ID: {:#X})", id),
        };
        let driver_version = unsafe { devices.adapter.CheckInterfaceSupport(&IDXGIDevice::IID) }
            .map(|version| {
                format!(
                    "{}.{}.{}.{}",
                    version >> 48,
                    (version >> 32) & 0xFFFF,
                    (version >> 16) & 0xFFFF,
                    version & 0xFFFF
                )
            })
            .context("Failed to get gpu driver info")
            .log_err()
            .unwrap_or("Unknown Driver".to_string());
        Ok(GpuSpecs {
            is_software_emulated,
            device_name,
            driver_name,
            driver_info: driver_version,
        })
    }

    /// Resumes drawing after the scene has been rebuilt with the recovered device.
    pub fn mark_drawable(&mut self) {
        self.skip_draws = false;
    }
}

impl DirectXResources {
    pub fn new(
        devices: &DirectXRendererDevices,
        width: u32,
        height: u32,
        hwnd: HWND,
        disable_direct_composition: bool,
    ) -> Result<Self> {
        let swap_chain = if disable_direct_composition {
            create_swap_chain(&devices.dxgi_factory, &devices.device, hwnd, width, height)?
        } else {
            create_swap_chain_for_composition(
                &devices.dxgi_factory,
                &devices.device,
                width,
                height,
            )?
        };

        let (
            render_target,
            render_target_view,
            depth_stencil_texture,
            depth_stencil_view,
            viewport,
        ) = create_resources(devices, &swap_chain, width, height)?;
        set_rasterizer_state(&devices.device, &devices.device_context)?;

        Ok(Self {
            swap_chain,
            render_target: Some(render_target),
            render_target_view,
            depth_stencil_texture,
            depth_stencil_view,
            viewport,
        })
    }

    #[inline]
    fn recreate_resources(
        &mut self,
        devices: &DirectXRendererDevices,
        width: u32,
        height: u32,
    ) -> Result<()> {
        let (
            render_target,
            render_target_view,
            depth_stencil_texture,
            depth_stencil_view,
            viewport,
        ) = create_resources(devices, &self.swap_chain, width, height)?;
        self.render_target = Some(render_target);
        self.render_target_view = render_target_view;
        self.depth_stencil_texture = depth_stencil_texture;
        self.depth_stencil_view = depth_stencil_view;
        self.viewport = viewport;
        Ok(())
    }
}

impl DirectXRenderPipelines {
    pub fn new(device: &ID3D11Device) -> Result<Self> {
        let shadow_pipeline = PipelineState::new(
            device,
            "shadow_pipeline",
            ShaderModule::Shadow,
            4,
            create_blend_state(device)?,
        )?;
        let quad_pipeline = PipelineState::new(
            device,
            "quad_pipeline",
            ShaderModule::Quad,
            64,
            create_blend_state(device)?,
        )?;
        let path_tile_pipeline = PipelineState::new(
            device,
            "path_tile_pipeline",
            ShaderModule::PathTile,
            64,
            create_blend_state(device)?,
        )?;
        let path_curves = StructuredBuffer::new(device, "path_curves", 256)?;
        let path_paints = StructuredBuffer::new(device, "path_paints", 64)?;
        let underline_pipeline = PipelineState::new(
            device,
            "underline_pipeline",
            ShaderModule::Underline,
            4,
            create_blend_state(device)?,
        )?;
        let mono_sprites = PipelineState::new(
            device,
            "monochrome_sprite_pipeline",
            ShaderModule::MonochromeSprite,
            512,
            create_blend_state(device)?,
        )?;
        let subpixel_sprites = PipelineState::new(
            device,
            "subpixel_sprite_pipeline",
            ShaderModule::SubpixelSprite,
            512,
            create_blend_state_for_subpixel_rendering(device)?,
        )?;
        let poly_sprites = PipelineState::new(
            device,
            "polychrome_sprite_pipeline",
            ShaderModule::PolychromeSprite,
            16,
            create_blend_state(device)?,
        )?;
        let opaque_quad_pipeline = OpaqueQuadPipeline::new(device)?;

        Ok(Self {
            shadow_pipeline,
            quad_pipeline,
            opaque_quad_pipeline,
            path_tile_pipeline,
            path_curves,
            path_paints,
            underline_pipeline,
            mono_sprites,
            subpixel_sprites,
            poly_sprites,
        })
    }
}

impl DirectComposition {
    pub fn new(dxgi_device: &IDXGIDevice, hwnd: HWND) -> Result<Self> {
        let comp_device = get_comp_device(dxgi_device)?;
        let comp_target = unsafe { comp_device.CreateTargetForHwnd(hwnd, false) }?;
        let comp_visual = unsafe { comp_device.CreateVisual() }?;

        Ok(Self {
            comp_device,
            comp_target,
            comp_visual,
        })
    }

    pub fn set_swap_chain(&self, swap_chain: &IDXGISwapChain1) -> Result<()> {
        unsafe {
            self.comp_visual.SetContent(swap_chain)?;
            self.comp_target.SetRoot(&self.comp_visual)?;
            self.comp_device.Commit()?;
        }
        Ok(())
    }
}

impl DirectXGlobalElements {
    pub fn new(device: &ID3D11Device) -> Result<Self> {
        let global_params_buffer = create_constant_buffer::<GlobalParams>(device)?;
        let batch_params_buffer = create_constant_buffer::<BatchParams>(device)?;

        let sampler = unsafe {
            let desc = D3D11_SAMPLER_DESC {
                Filter: D3D11_FILTER_MIN_MAG_MIP_LINEAR,
                AddressU: D3D11_TEXTURE_ADDRESS_CLAMP,
                AddressV: D3D11_TEXTURE_ADDRESS_CLAMP,
                AddressW: D3D11_TEXTURE_ADDRESS_CLAMP,
                MipLODBias: 0.0,
                MaxAnisotropy: 1,
                ComparisonFunc: D3D11_COMPARISON_ALWAYS,
                BorderColor: [0.0; 4],
                MinLOD: 0.0,
                MaxLOD: D3D11_FLOAT32_MAX,
            };
            let mut output = None;
            device.CreateSamplerState(&desc, Some(&mut output))?;
            output
        };

        Ok(Self {
            global_params_buffer,
            batch_params_buffer,
            sampler,
        })
    }
}

#[derive(Debug, Default)]
#[repr(C)]
struct GlobalParams {
    gamma_ratios: [f32; 4],
    viewport_size: [f32; 2],
    grayscale_enhanced_contrast: f32,
    subpixel_enhanced_contrast: f32,
    is_bgr: u32,
    depth_scale: f32,
    _pad: [u32; 2],
}

#[derive(Clone, Copy, Debug, Default)]
#[repr(C, align(16))]
struct BatchParams {
    start_index: u32,
    _padding: [u32; 3],
}

struct StructuredBuffer<T> {
    label: &'static str,
    buffer: ID3D11Buffer,
    capacity: usize,
    view: Option<ID3D11ShaderResourceView>,
    _marker: std::marker::PhantomData<T>,
}

impl<T> StructuredBuffer<T> {
    fn new(device: &ID3D11Device, label: &'static str, capacity: usize) -> Result<Self> {
        let buffer = create_buffer(device, std::mem::size_of::<T>(), capacity)?;
        let view = create_buffer_view(device, &buffer)?;
        Ok(StructuredBuffer {
            label,
            buffer,
            capacity,
            view,
            _marker: std::marker::PhantomData,
        })
    }

    fn write(
        &mut self,
        device: &ID3D11Device,
        device_context: &ID3D11DeviceContext,
        data: &[T],
    ) -> Result<()> {
        self.ensure_capacity(device, data.len())?;
        update_buffer(device_context, &self.buffer, data)
    }

    fn ensure_capacity(&mut self, device: &ID3D11Device, len: usize) -> Result<()> {
        if self.capacity < len {
            let element_size = std::mem::size_of::<T>().max(1);
            let required_size = len.checked_mul(element_size);
            anyhow::ensure!(
                required_size.is_some_and(|size| size <= MAX_INSTANCE_BUFFER_SIZE),
                "{} buffer needs {len} elements of {element_size} bytes, above the maximum of {MAX_INSTANCE_BUFFER_SIZE} bytes",
                self.label
            );
            let new_capacity = len
                .next_power_of_two()
                .min(MAX_INSTANCE_BUFFER_SIZE / element_size);
            log::debug!(
                "Updating {} buffer size from {} to {}",
                self.label,
                self.capacity,
                new_capacity
            );
            let buffer = create_buffer(device, std::mem::size_of::<T>(), new_capacity)?;
            let view = create_buffer_view(device, &buffer)?;
            self.buffer = buffer;
            self.view = view;
            self.capacity = new_capacity;
        }
        Ok(())
    }
}

struct PipelineState<T> {
    vertex: ID3D11VertexShader,
    fragment: ID3D11PixelShader,
    instances: StructuredBuffer<T>,
    blend_state: ID3D11BlendState,
    depth_stencil_state: ID3D11DepthStencilState,
}

impl<T> PipelineState<T> {
    fn new(
        device: &ID3D11Device,
        label: &'static str,
        shader_module: ShaderModule,
        buffer_size: usize,
        blend_state: ID3D11BlendState,
    ) -> Result<Self> {
        let vertex =
            create_vertex_shader(device, shader_bytes(shader_module, ShaderStage::Vertex)?)?;
        let fragment =
            create_fragment_shader(device, shader_bytes(shader_module, ShaderStage::Fragment)?)?;

        Ok(PipelineState {
            vertex,
            fragment,
            instances: StructuredBuffer::new(device, label, buffer_size)?,
            blend_state,
            depth_stencil_state: create_depth_stencil_state(device, D3D11_DEPTH_WRITE_MASK_ZERO)?,
        })
    }

    fn update_buffer(
        &mut self,
        device: &ID3D11Device,
        device_context: &ID3D11DeviceContext,
        data: &[T],
    ) -> Result<()> {
        self.instances.write(device, device_context, data)
    }

    fn draw_range(
        &self,
        device_context: &ID3D11DeviceContext,
        batch_params_buffer: &ID3D11Buffer,
        first_instance: u32,
        instance_count: u32,
    ) -> Result<()> {
        self.ensure_range(first_instance, instance_count)?;
        update_batch_start(device_context, batch_params_buffer, first_instance)?;
        set_pipeline_state(
            device_context,
            slice::from_ref(&self.instances.view),
            D3D_PRIMITIVE_TOPOLOGY_TRIANGLESTRIP,
            &self.vertex,
            &self.fragment,
            &self.blend_state,
            &self.depth_stencil_state,
        );
        unsafe {
            device_context.DrawInstanced(4, instance_count, 0, 0);
        }
        Ok(())
    }

    fn draw_range_with_texture(
        &self,
        device_context: &ID3D11DeviceContext,
        texture: &[Option<ID3D11ShaderResourceView>],
        batch_params_buffer: &ID3D11Buffer,
        sampler: &[Option<ID3D11SamplerState>],
        first_instance: u32,
        instance_count: u32,
    ) -> Result<()> {
        self.ensure_range(first_instance, instance_count)?;
        update_batch_start(device_context, batch_params_buffer, first_instance)?;
        set_pipeline_state(
            device_context,
            slice::from_ref(&self.instances.view),
            D3D_PRIMITIVE_TOPOLOGY_TRIANGLESTRIP,
            &self.vertex,
            &self.fragment,
            &self.blend_state,
            &self.depth_stencil_state,
        );
        unsafe {
            device_context.PSSetSamplers(0, Some(sampler));
            device_context.VSSetShaderResources(0, Some(texture));
            device_context.PSSetShaderResources(0, Some(texture));
            device_context.DrawInstanced(4, instance_count, 0, 0);
            let unbound = [None];
            device_context.VSSetShaderResources(0, Some(&unbound));
            device_context.PSSetShaderResources(0, Some(&unbound));
        }
        Ok(())
    }

    fn ensure_range(&self, first_instance: u32, instance_count: u32) -> Result<()> {
        anyhow::ensure!(
            first_instance as usize + instance_count as usize <= self.instances.capacity,
            "DirectX instance range exceeds the {} buffer",
            self.instances.label
        );
        Ok(())
    }
}

/// Draws opaque rectangles ahead of everything else, writing depth so that
/// later passes skip the pixels they cover.
struct OpaqueQuadPipeline {
    vertex: ID3D11VertexShader,
    fragment: ID3D11PixelShader,
    blend_state: ID3D11BlendState,
    depth_stencil_state: ID3D11DepthStencilState,
}

impl OpaqueQuadPipeline {
    fn new(device: &ID3D11Device) -> Result<Self> {
        let vertex = create_vertex_shader(
            device,
            shader_bytes(ShaderModule::OpaqueQuad, ShaderStage::Vertex)?,
        )?;
        let fragment = create_fragment_shader(
            device,
            shader_bytes(ShaderModule::OpaqueQuad, ShaderStage::Fragment)?,
        )?;
        Ok(OpaqueQuadPipeline {
            vertex,
            fragment,
            blend_state: create_opaque_blend_state(device)?,
            depth_stencil_state: create_depth_stencil_state(device, D3D11_DEPTH_WRITE_MASK_ALL)?,
        })
    }

    /// Draws `quad_count` quads from `first` on, last first. The vertex shader drops all but opaque
    /// rectangles.
    fn draw(
        &self,
        device_context: &ID3D11DeviceContext,
        quad_pipeline: &PipelineState<Quad>,
        batch_params_buffer: &ID3D11Buffer,
        first: u32,
        quad_count: u32,
    ) -> Result<()> {
        if quad_count == 0 {
            return Ok(());
        }
        quad_pipeline.ensure_range(first, quad_count)?;
        // Drawing front to back lets the depth test skip pixels that a later
        // quad already covers.
        update_batch_start(device_context, batch_params_buffer, first + quad_count - 1)?;
        set_pipeline_state(
            device_context,
            slice::from_ref(&quad_pipeline.instances.view),
            D3D_PRIMITIVE_TOPOLOGY_TRIANGLESTRIP,
            &self.vertex,
            &self.fragment,
            &self.blend_state,
            &self.depth_stencil_state,
        );
        unsafe { device_context.DrawInstanced(4, quad_count, 0, 0) };
        Ok(())
    }
}

impl Drop for D3D11Renderer {
    fn drop(&mut self) {
        #[cfg(debug_assertions)]
        if let Some(devices) = &self.devices {
            report_live_objects(&devices.device).ok();
        }
    }
}

#[inline]
fn get_comp_device(dxgi_device: &IDXGIDevice) -> Result<IDCompositionDevice> {
    Ok(unsafe { DCompositionCreateDevice(dxgi_device)? })
}

fn create_swap_chain_for_composition(
    dxgi_factory: &IDXGIFactory6,
    device: &ID3D11Device,
    width: u32,
    height: u32,
) -> Result<IDXGISwapChain1> {
    let desc = DXGI_SWAP_CHAIN_DESC1 {
        Width: width,
        Height: height,
        Format: RENDER_TARGET_FORMAT,
        Stereo: false.into(),
        SampleDesc: DXGI_SAMPLE_DESC {
            Count: 1,
            Quality: 0,
        },
        BufferUsage: DXGI_USAGE_RENDER_TARGET_OUTPUT,
        BufferCount: BUFFER_COUNT as u32,
        // Composition SwapChains only support the DXGI_SCALING_STRETCH Scaling.
        Scaling: DXGI_SCALING_STRETCH,
        SwapEffect: DXGI_SWAP_EFFECT_FLIP_SEQUENTIAL,
        AlphaMode: DXGI_ALPHA_MODE_PREMULTIPLIED,
        Flags: 0,
    };
    Ok(unsafe { dxgi_factory.CreateSwapChainForComposition(device, &desc, None)? })
}

fn create_swap_chain(
    dxgi_factory: &IDXGIFactory6,
    device: &ID3D11Device,
    hwnd: HWND,
    width: u32,
    height: u32,
) -> Result<IDXGISwapChain1> {
    use windows::Win32::Graphics::Dxgi::DXGI_MWA_NO_ALT_ENTER;

    let desc = DXGI_SWAP_CHAIN_DESC1 {
        Width: width,
        Height: height,
        Format: RENDER_TARGET_FORMAT,
        Stereo: false.into(),
        SampleDesc: DXGI_SAMPLE_DESC {
            Count: 1,
            Quality: 0,
        },
        BufferUsage: DXGI_USAGE_RENDER_TARGET_OUTPUT,
        BufferCount: BUFFER_COUNT as u32,
        Scaling: DXGI_SCALING_NONE,
        SwapEffect: DXGI_SWAP_EFFECT_FLIP_SEQUENTIAL,
        AlphaMode: DXGI_ALPHA_MODE_IGNORE,
        Flags: 0,
    };
    let swap_chain =
        unsafe { dxgi_factory.CreateSwapChainForHwnd(device, hwnd, &desc, None, None) }?;
    unsafe { dxgi_factory.MakeWindowAssociation(hwnd, DXGI_MWA_NO_ALT_ENTER) }?;
    Ok(swap_chain)
}

#[inline]
fn create_resources(
    devices: &DirectXRendererDevices,
    swap_chain: &IDXGISwapChain1,
    width: u32,
    height: u32,
) -> Result<(
    ID3D11Texture2D,
    Option<ID3D11RenderTargetView>,
    ID3D11Texture2D,
    Option<ID3D11DepthStencilView>,
    D3D11_VIEWPORT,
)> {
    let (render_target, render_target_view) =
        create_render_target_and_its_view(swap_chain, &devices.device)?;
    let (depth_stencil_texture, depth_stencil_view) =
        create_depth_stencil_texture_and_view(&devices.device, width, height)?;
    let viewport = set_viewport(&devices.device_context, width as f32, height as f32);
    Ok((
        render_target,
        render_target_view,
        depth_stencil_texture,
        depth_stencil_view,
        viewport,
    ))
}

#[inline]
fn create_render_target_and_its_view(
    swap_chain: &IDXGISwapChain1,
    device: &ID3D11Device,
) -> Result<(ID3D11Texture2D, Option<ID3D11RenderTargetView>)> {
    let render_target: ID3D11Texture2D = unsafe { swap_chain.GetBuffer(0) }?;
    let mut render_target_view = None;
    unsafe { device.CreateRenderTargetView(&render_target, None, Some(&mut render_target_view))? };
    Ok((render_target, render_target_view))
}

#[inline]
fn set_viewport(device_context: &ID3D11DeviceContext, width: f32, height: f32) -> D3D11_VIEWPORT {
    let viewport = [D3D11_VIEWPORT {
        TopLeftX: 0.0,
        TopLeftY: 0.0,
        Width: width,
        Height: height,
        MinDepth: 0.0,
        MaxDepth: 1.0,
    }];
    unsafe { device_context.RSSetViewports(Some(&viewport)) };
    viewport[0]
}

#[inline]
fn create_depth_stencil_texture_and_view(
    device: &ID3D11Device,
    width: u32,
    height: u32,
) -> Result<(ID3D11Texture2D, Option<ID3D11DepthStencilView>)> {
    let texture = unsafe {
        let mut output = None;
        let desc = D3D11_TEXTURE2D_DESC {
            Width: width,
            Height: height,
            MipLevels: 1,
            ArraySize: 1,
            Format: DXGI_FORMAT_D32_FLOAT,
            SampleDesc: DXGI_SAMPLE_DESC {
                Count: 1,
                Quality: 0,
            },
            Usage: D3D11_USAGE_DEFAULT,
            BindFlags: D3D11_BIND_DEPTH_STENCIL.0 as u32,
            CPUAccessFlags: 0,
            MiscFlags: 0,
        };
        device.CreateTexture2D(&desc, None, Some(&mut output))?;
        output.unwrap()
    };
    let mut view = None;
    unsafe { device.CreateDepthStencilView(&texture, None, Some(&mut view))? };
    Ok((texture, view))
}

#[inline]
fn set_rasterizer_state(device: &ID3D11Device, device_context: &ID3D11DeviceContext) -> Result<()> {
    let desc = D3D11_RASTERIZER_DESC {
        FillMode: D3D11_FILL_SOLID,
        CullMode: D3D11_CULL_NONE,
        FrontCounterClockwise: false.into(),
        DepthBias: 0,
        DepthBiasClamp: 0.0,
        SlopeScaledDepthBias: 0.0,
        DepthClipEnable: true.into(),
        ScissorEnable: false.into(),
        MultisampleEnable: true.into(),
        AntialiasedLineEnable: false.into(),
    };
    let rasterizer_state = unsafe {
        let mut state = None;
        device.CreateRasterizerState(&desc, Some(&mut state))?;
        state.unwrap()
    };
    unsafe { device_context.RSSetState(&rasterizer_state) };
    Ok(())
}

// https://learn.microsoft.com/en-us/windows/win32/api/d3d11/ns-d3d11-d3d11_blend_desc
#[inline]
fn create_blend_state(device: &ID3D11Device) -> Result<ID3D11BlendState> {
    let mut desc = D3D11_BLEND_DESC::default();
    desc.RenderTarget[0].BlendEnable = true.into();
    desc.RenderTarget[0].BlendOp = D3D11_BLEND_OP_ADD;
    desc.RenderTarget[0].BlendOpAlpha = D3D11_BLEND_OP_ADD;
    desc.RenderTarget[0].SrcBlend = D3D11_BLEND_SRC_ALPHA;
    desc.RenderTarget[0].SrcBlendAlpha = D3D11_BLEND_ONE;
    desc.RenderTarget[0].DestBlend = D3D11_BLEND_INV_SRC_ALPHA;
    desc.RenderTarget[0].DestBlendAlpha = D3D11_BLEND_INV_SRC_ALPHA;
    desc.RenderTarget[0].RenderTargetWriteMask = D3D11_COLOR_WRITE_ENABLE_ALL.0 as u8;
    unsafe {
        let mut state = None;
        device.CreateBlendState(&desc, Some(&mut state))?;
        Ok(state.unwrap())
    }
}

/// Smooth between pixels and between the picture's sizes, its edge going on past it.
fn create_liquid_sampler(device: &ID3D11Device) -> Result<Option<ID3D11SamplerState>> {
    let desc = D3D11_SAMPLER_DESC {
        Filter: D3D11_FILTER_MIN_MAG_MIP_LINEAR,
        AddressU: D3D11_TEXTURE_ADDRESS_CLAMP,
        AddressV: D3D11_TEXTURE_ADDRESS_CLAMP,
        AddressW: D3D11_TEXTURE_ADDRESS_CLAMP,
        MaxAnisotropy: 1,
        ComparisonFunc: D3D11_COMPARISON_ALWAYS,
        MaxLOD: D3D11_FLOAT32_MAX,
        ..Default::default()
    };
    let mut sampler = None;
    unsafe { device.CreateSamplerState(&desc, Some(&mut sampler)) }?;
    Ok(sampler)
}

/// The picture on the card with every smaller size of it.
fn create_liquid_texture(devices: &DirectXRendererDevices, picture: &gpui::LiquidPicture) -> Result<Option<ID3D11ShaderResourceView>> {
    let (w, h) = (picture.width, picture.height);
    anyhow::ensure!(w > 0 && h > 0 && picture.bgra.len() >= w as usize * h as usize * 4, "a liquid's picture is short");
    let desc = D3D11_TEXTURE2D_DESC {
        Width: w,
        Height: h,
        MipLevels: 0,
        ArraySize: 1,
        Format: DXGI_FORMAT_B8G8R8A8_UNORM,
        SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
        Usage: D3D11_USAGE_DEFAULT,
        BindFlags: (D3D11_BIND_SHADER_RESOURCE.0 | D3D11_BIND_RENDER_TARGET.0) as u32,
        CPUAccessFlags: 0,
        MiscFlags: D3D11_RESOURCE_MISC_GENERATE_MIPS.0 as u32,
    };
    let mut texture = None;
    let mut view = None;
    unsafe {
        devices.device.CreateTexture2D(&desc, None, Some(&mut texture))?;
        let texture: ID3D11Texture2D = texture.context("no texture for a liquid's picture")?;
        devices.device_context.UpdateSubresource(&texture, 0, None, picture.bgra.as_ptr().cast(), w * 4, 0);
        devices.device.CreateShaderResourceView(&texture, None, Some(&mut view))?;
        devices.device_context.GenerateMips(view.as_ref().context("no view of a liquid's picture")?);
    }
    Ok(view)
}

#[inline]
fn create_opaque_blend_state(device: &ID3D11Device) -> Result<ID3D11BlendState> {
    let mut desc = D3D11_BLEND_DESC::default();
    desc.RenderTarget[0].BlendEnable = false.into();
    desc.RenderTarget[0].BlendOp = D3D11_BLEND_OP_ADD;
    desc.RenderTarget[0].BlendOpAlpha = D3D11_BLEND_OP_ADD;
    desc.RenderTarget[0].SrcBlend = D3D11_BLEND_ONE;
    desc.RenderTarget[0].SrcBlendAlpha = D3D11_BLEND_ONE;
    desc.RenderTarget[0].DestBlend = D3D11_BLEND_ZERO;
    desc.RenderTarget[0].DestBlendAlpha = D3D11_BLEND_ZERO;
    desc.RenderTarget[0].RenderTargetWriteMask = D3D11_COLOR_WRITE_ENABLE_ALL.0 as u8;
    unsafe {
        let mut state = None;
        device.CreateBlendState(&desc, Some(&mut state))?;
        Ok(state.unwrap())
    }
}

#[inline]
fn create_depth_stencil_state(
    device: &ID3D11Device,
    write_mask: D3D11_DEPTH_WRITE_MASK,
) -> Result<ID3D11DepthStencilState> {
    let stencil_op = D3D11_DEPTH_STENCILOP_DESC {
        StencilFailOp: D3D11_STENCIL_OP_KEEP,
        StencilDepthFailOp: D3D11_STENCIL_OP_KEEP,
        StencilPassOp: D3D11_STENCIL_OP_KEEP,
        StencilFunc: D3D11_COMPARISON_ALWAYS,
    };
    let desc = D3D11_DEPTH_STENCIL_DESC {
        DepthEnable: true.into(),
        DepthWriteMask: write_mask,
        DepthFunc: D3D11_COMPARISON_GREATER,
        StencilEnable: false.into(),
        StencilReadMask: D3D11_DEFAULT_STENCIL_READ_MASK as u8,
        StencilWriteMask: D3D11_DEFAULT_STENCIL_WRITE_MASK as u8,
        FrontFace: stencil_op,
        BackFace: stencil_op,
    };
    unsafe {
        let mut state = None;
        device.CreateDepthStencilState(&desc, Some(&mut state))?;
        Ok(state.unwrap())
    }
}

#[inline]
fn create_blend_state_for_subpixel_rendering(device: &ID3D11Device) -> Result<ID3D11BlendState> {
    let mut desc = D3D11_BLEND_DESC::default();
    desc.RenderTarget[0].BlendEnable = true.into();
    desc.RenderTarget[0].BlendOp = D3D11_BLEND_OP_ADD;
    desc.RenderTarget[0].BlendOpAlpha = D3D11_BLEND_OP_ADD;
    desc.RenderTarget[0].SrcBlend = D3D11_BLEND_SRC1_COLOR;
    desc.RenderTarget[0].DestBlend = D3D11_BLEND_INV_SRC1_COLOR;
    // It does not make sense to draw transparent subpixel-rendered text, since it cannot be meaningfully alpha-blended onto anything else.
    desc.RenderTarget[0].SrcBlendAlpha = D3D11_BLEND_ONE;
    desc.RenderTarget[0].DestBlendAlpha = D3D11_BLEND_ZERO;
    desc.RenderTarget[0].RenderTargetWriteMask =
        D3D11_COLOR_WRITE_ENABLE_ALL.0 as u8 & !D3D11_COLOR_WRITE_ENABLE_ALPHA.0 as u8;

    unsafe {
        let mut state = None;
        device.CreateBlendState(&desc, Some(&mut state))?;
        Ok(state.unwrap())
    }
}

#[inline]
fn create_vertex_shader(device: &ID3D11Device, bytes: &[u8]) -> Result<ID3D11VertexShader> {
    unsafe {
        let mut shader = None;
        device.CreateVertexShader(bytes, None, Some(&mut shader))?;
        Ok(shader.unwrap())
    }
}

#[inline]
fn create_fragment_shader(device: &ID3D11Device, bytes: &[u8]) -> Result<ID3D11PixelShader> {
    unsafe {
        let mut shader = None;
        device.CreatePixelShader(bytes, None, Some(&mut shader))?;
        Ok(shader.unwrap())
    }
}

#[inline]
fn create_constant_buffer<T>(device: &ID3D11Device) -> Result<Option<ID3D11Buffer>> {
    const { assert!(std::mem::size_of::<T>() != 0 && std::mem::size_of::<T>().is_multiple_of(16)) };
    let desc = D3D11_BUFFER_DESC {
        ByteWidth: std::mem::size_of::<T>() as u32,
        Usage: D3D11_USAGE_DYNAMIC,
        BindFlags: D3D11_BIND_CONSTANT_BUFFER.0 as u32,
        CPUAccessFlags: D3D11_CPU_ACCESS_WRITE.0 as u32,
        MiscFlags: 0,
        StructureByteStride: 0,
    };
    let mut buffer = None;
    unsafe { device.CreateBuffer(&desc, None, Some(&mut buffer)) }?;
    Ok(buffer)
}

#[inline]
fn create_buffer(
    device: &ID3D11Device,
    element_size: usize,
    buffer_size: usize,
) -> Result<ID3D11Buffer> {
    let byte_width = element_size
        .checked_mul(buffer_size)
        .and_then(|size| u32::try_from(size).ok())
        .context("structured buffer size overflows u32")?;
    let desc = D3D11_BUFFER_DESC {
        ByteWidth: byte_width,
        Usage: D3D11_USAGE_DYNAMIC,
        BindFlags: D3D11_BIND_SHADER_RESOURCE.0 as u32,
        CPUAccessFlags: D3D11_CPU_ACCESS_WRITE.0 as u32,
        MiscFlags: D3D11_RESOURCE_MISC_BUFFER_STRUCTURED.0 as u32,
        StructureByteStride: u32::try_from(element_size)
            .context("structured buffer stride overflows u32")?,
    };
    let mut buffer = None;
    unsafe { device.CreateBuffer(&desc, None, Some(&mut buffer)) }?;
    Ok(buffer.unwrap())
}

#[inline]
fn create_buffer_view(
    device: &ID3D11Device,
    buffer: &ID3D11Buffer,
) -> Result<Option<ID3D11ShaderResourceView>> {
    let mut view = None;
    unsafe { device.CreateShaderResourceView(buffer, None, Some(&mut view)) }?;
    Ok(view)
}

#[inline]
fn update_buffer<T>(
    device_context: &ID3D11DeviceContext,
    buffer: &ID3D11Buffer,
    data: &[T],
) -> Result<()> {
    unsafe {
        let mut dest = std::mem::zeroed();
        device_context.Map(buffer, 0, D3D11_MAP_WRITE_DISCARD, 0, Some(&mut dest))?;
        std::ptr::copy_nonoverlapping(data.as_ptr(), dest.pData as _, data.len());
        device_context.Unmap(buffer, 0);
    }
    Ok(())
}

#[inline]
fn update_batch_start(
    device_context: &ID3D11DeviceContext,
    buffer: &ID3D11Buffer,
    first_instance: u32,
) -> Result<()> {
    update_buffer(
        device_context,
        buffer,
        &[BatchParams {
            start_index: first_instance,
            _padding: [0; 3],
        }],
    )
}

#[inline]
fn set_pipeline_state(
    device_context: &ID3D11DeviceContext,
    buffer_view: &[Option<ID3D11ShaderResourceView>],
    topology: D3D_PRIMITIVE_TOPOLOGY,
    vertex_shader: &ID3D11VertexShader,
    fragment_shader: &ID3D11PixelShader,
    blend_state: &ID3D11BlendState,
    depth_stencil_state: &ID3D11DepthStencilState,
) {
    unsafe {
        device_context.VSSetShaderResources(1, Some(buffer_view));
        device_context.PSSetShaderResources(1, Some(buffer_view));
        device_context.IASetPrimitiveTopology(topology);
        device_context.VSSetShader(vertex_shader, None);
        device_context.PSSetShader(fragment_shader, None);
        device_context.OMSetBlendState(blend_state, None, 0xFFFFFFFF);
        device_context.OMSetDepthStencilState(depth_stencil_state, 0);
    }
}

#[cfg(debug_assertions)]
fn report_live_objects(device: &ID3D11Device) -> Result<()> {
    let debug_device: ID3D11Debug = device.cast()?;
    unsafe {
        debug_device.ReportLiveDeviceObjects(D3D11_RLDO_DETAIL)?;
    }
    Ok(())
}

const BUFFER_COUNT: usize = 3;

pub(crate) mod shader_resources {
    use anyhow::Result;

    #[derive(Copy, Clone, Debug, Eq, PartialEq)]
    pub(crate) enum ShaderModule {
        Quad,
        OpaqueQuad,
        Shadow,
        Underline,
        PathTile,
        MonochromeSprite,
        SubpixelSprite,
        PolychromeSprite,
        Liquid,
        Drop,
        Living,
        Mix,
    }

    #[derive(Copy, Clone, Debug, Eq, PartialEq)]
    pub(crate) enum ShaderStage {
        Vertex,
        Fragment,
    }

    macro_rules! compiled_shader {
        ($name:literal) => {
            include_bytes!(concat!(env!("OUT_DIR"), "/", $name, ".cso"))
        };
    }

    pub(crate) fn shader_bytes(module: ShaderModule, stage: ShaderStage) -> Result<&'static [u8]> {
        let bytes: &'static [u8] = match (module, stage) {
            (ShaderModule::Quad, ShaderStage::Vertex) => compiled_shader!("quad_vs"),
            (ShaderModule::Quad, ShaderStage::Fragment) => compiled_shader!("quad_ps"),
            (ShaderModule::OpaqueQuad, ShaderStage::Vertex) => compiled_shader!("opaque_quad_vs"),
            (ShaderModule::OpaqueQuad, ShaderStage::Fragment) => compiled_shader!("opaque_quad_ps"),
            (ShaderModule::Shadow, ShaderStage::Vertex) => compiled_shader!("shadow_vs"),
            (ShaderModule::Shadow, ShaderStage::Fragment) => compiled_shader!("shadow_ps"),
            (ShaderModule::Underline, ShaderStage::Vertex) => compiled_shader!("underline_vs"),
            (ShaderModule::Underline, ShaderStage::Fragment) => compiled_shader!("underline_ps"),
            (ShaderModule::PathTile, ShaderStage::Vertex) => compiled_shader!("path_tile_vs"),
            (ShaderModule::PathTile, ShaderStage::Fragment) => compiled_shader!("path_tile_ps"),
            (ShaderModule::MonochromeSprite, ShaderStage::Vertex) => {
                compiled_shader!("monochrome_sprite_vs")
            }
            (ShaderModule::MonochromeSprite, ShaderStage::Fragment) => {
                compiled_shader!("monochrome_sprite_ps")
            }
            (ShaderModule::SubpixelSprite, ShaderStage::Vertex) => {
                compiled_shader!("subpixel_sprite_vs")
            }
            (ShaderModule::SubpixelSprite, ShaderStage::Fragment) => {
                compiled_shader!("subpixel_sprite_ps")
            }
            (ShaderModule::PolychromeSprite, ShaderStage::Vertex) => {
                compiled_shader!("polychrome_sprite_vs")
            }
            (ShaderModule::PolychromeSprite, ShaderStage::Fragment) => {
                compiled_shader!("polychrome_sprite_ps")
            }
            (ShaderModule::Liquid, ShaderStage::Vertex) => compiled_shader!("liquid_vs"),
            (ShaderModule::Liquid, ShaderStage::Fragment) => compiled_shader!("liquid_ps"),
            (ShaderModule::Drop, ShaderStage::Vertex) => compiled_shader!("drop_vs"),
            (ShaderModule::Drop, ShaderStage::Fragment) => compiled_shader!("drop_ps"),
            (ShaderModule::Living, ShaderStage::Vertex) => compiled_shader!("living_vs"),
            (ShaderModule::Living, ShaderStage::Fragment) => compiled_shader!("living_ps"),
            (ShaderModule::Mix, ShaderStage::Vertex) => compiled_shader!("mix_vs"),
            (ShaderModule::Mix, ShaderStage::Fragment) => compiled_shader!("mix_ps"),
        };
        // The build script emits empty placeholders when it cannot run fxc.exe.
        anyhow::ensure!(
            !bytes.is_empty(),
            "gpui_renderer_d3d11 was built without compiled shaders; see build.rs"
        );
        Ok(bytes)
    }
}
