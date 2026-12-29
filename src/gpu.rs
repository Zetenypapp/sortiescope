//! Draws a `Picture` with the graphics card into an image of its own, which the window then shows.
use eframe::egui::{mutex::RwLock, TextureId};
use eframe::egui_wgpu::{RenderState, Renderer};
use eframe::wgpu::{self, util::DeviceExt};
use sortiescope::world::{shapes, Picture};
use std::sync::Arc;

const FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;
const DEPTH: wgpu::TextureFormat = wgpu::TextureFormat::Depth32Float;
const SUM: wgpu::TextureFormat = wgpu::TextureFormat::Rgba16Float;
const SMOOTH: u32 = 4;
const SUN: [f32; 3] = [-0.6433, 0.4913, 0.5848];

struct Target {
    size: [u32; 2],
    color: wgpu::TextureView,
    depth: wgpu::TextureView,
    /// One picture, and the finished mix of many.
    done: wgpu::TextureView,
    sum: wgpu::TextureView,
    last: wgpu::Texture,
    shown: wgpu::TextureView,
    add: wgpu::BindGroup,
    end: wgpu::BindGroup,
}

pub struct Gpu {
    device: wgpu::Device,
    queue: wgpu::Queue,
    /// The window's own drawing. None while a video is made.
    window: Option<Arc<RwLock<Renderer>>>,
    copies: wgpu::BindGroupLayout,
    add: wgpu::RenderPipeline,
    end: wgpu::RenderPipeline,
    part: wgpu::Buffer,
    whole: wgpu::Buffer,
    sky: wgpu::RenderPipeline,
    solid: wgpu::RenderPipeline,
    glow: wgpu::RenderPipeline,
    eye: wgpu::Buffer,
    group: wgpu::BindGroup,
    shapes: Vec<(wgpu::Buffer, u32)>,
    target: Option<Target>,
    id: Option<TextureId>,
}

fn bytes(v: &[f32]) -> &[u8] {
    // Any four bytes of a number are fine as bytes.
    unsafe { std::slice::from_raw_parts(v.as_ptr().cast(), std::mem::size_of_val(v)) }
}

impl Gpu {
    pub fn window(rs: RenderState) -> Self {
        Self::new(rs.device, rs.queue, Some(rs.renderer))
    }
    /// A second one on the same card, to draw on its own.
    pub fn beside(&self) -> Self {
        Self::new(self.device.clone(), self.queue.clone(), None)
    }

    pub fn new(device: wgpu::Device, queue: wgpu::Queue, window: Option<Arc<RwLock<Renderer>>>) -> Self {
        let d = &device;
        let code = d.create_shader_module(wgpu::ShaderModuleDescriptor { label: Some("world"), source: wgpu::ShaderSource::Wgsl(include_str!("world.wgsl").into()) });
        let layout = d.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: None,
            entries: &[wgpu::BindGroupLayoutEntry { binding: 0, visibility: wgpu::ShaderStages::VERTEX_FRAGMENT, ty: wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Uniform, has_dynamic_offset: false, min_binding_size: None }, count: None }],
        });
        let eye = d.create_buffer(&wgpu::BufferDescriptor { label: None, size: 80, usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false });
        let group = d.create_bind_group(&wgpu::BindGroupDescriptor { label: None, layout: &layout, entries: &[wgpu::BindGroupEntry { binding: 0, resource: eye.as_entire_binding() }] });
        let main = d.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor { label: None, bind_group_layouts: &[Some(&layout)], immediate_size: 0 });
        let point = wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x3, 2 => Float32x4];
        let many = wgpu::vertex_attr_array![3 => Float32x3, 4 => Float32x3, 5 => Float32x3, 6 => Float32x3];
        let corner = || Some(wgpu::VertexBufferLayout { array_stride: 40, step_mode: wgpu::VertexStepMode::Vertex, attributes: &point });
        let each = || Some(wgpu::VertexBufferLayout { array_stride: 48, step_mode: wgpu::VertexStepMode::Instance, attributes: &many });
        let make = |vs: &str, fs: &str, buffers: &[Option<wgpu::VertexBufferLayout>], write: bool, blend: Option<wgpu::BlendState>| {
            d.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(fs), layout: Some(&main),
                vertex: wgpu::VertexState { module: &code, entry_point: Some(vs), compilation_options: Default::default(), buffers },
                primitive: Default::default(),
                depth_stencil: Some(wgpu::DepthStencilState { format: DEPTH, depth_write_enabled: Some(write), depth_compare: Some(if vs == "sky_corner" { wgpu::CompareFunction::Always } else { wgpu::CompareFunction::Greater }), stencil: Default::default(), bias: Default::default() }),
                multisample: wgpu::MultisampleState { count: SMOOTH, ..Default::default() },
                fragment: Some(wgpu::FragmentState { module: &code, entry_point: Some(fs), compilation_options: Default::default(), targets: &[Some(wgpu::ColorTargetState { format: FORMAT, blend, write_mask: wgpu::ColorWrites::ALL })] }),
                multiview_mask: None, cache: None,
            })
        };
        // The picture itself stays solid, whatever is mixed into it.
        let mix = wgpu::BlendState { color: wgpu::BlendState::ALPHA_BLENDING.color, alpha: wgpu::BlendComponent { src_factor: wgpu::BlendFactor::Zero, dst_factor: wgpu::BlendFactor::One, operation: wgpu::BlendOperation::Add } };
        let (sky, solid, glow) = (make("sky_corner", "sky", &[], false, None), make("body", "solid", &[corner(), each()], true, None), make("glow", "shine", &[corner()], false, Some(mix)));
        let copies = d.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: None,
            entries: &[
                wgpu::BindGroupLayoutEntry { binding: 0, visibility: wgpu::ShaderStages::FRAGMENT, ty: wgpu::BindingType::Texture { sample_type: wgpu::TextureSampleType::Float { filterable: false }, view_dimension: wgpu::TextureViewDimension::D2, multisampled: false }, count: None },
                wgpu::BindGroupLayoutEntry { binding: 1, visibility: wgpu::ShaderStages::FRAGMENT, ty: wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Uniform, has_dynamic_offset: false, min_binding_size: None }, count: None },
            ],
        });
        let flat = d.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor { label: None, bind_group_layouts: &[Some(&copies)], immediate_size: 0 });
        let plus = wgpu::BlendComponent { src_factor: wgpu::BlendFactor::One, dst_factor: wgpu::BlendFactor::One, operation: wgpu::BlendOperation::Add };
        let copy = |format, blend| {
            d.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some("copy"), layout: Some(&flat),
                vertex: wgpu::VertexState { module: &code, entry_point: Some("cover"), compilation_options: Default::default(), buffers: &[] },
                primitive: Default::default(), depth_stencil: None, multisample: Default::default(),
                fragment: Some(wgpu::FragmentState { module: &code, entry_point: Some("copy"), compilation_options: Default::default(), targets: &[Some(wgpu::ColorTargetState { format, blend, write_mask: wgpu::ColorWrites::ALL })] }),
                multiview_mask: None, cache: None,
            })
        };
        let (add, end) = (copy(SUM, Some(wgpu::BlendState { color: plus, alpha: plus })), copy(FORMAT, None));
        let number = |v: f32| d.create_buffer_init(&wgpu::util::BufferInitDescriptor { label: None, contents: bytes(&[v, 0.0, 0.0, 0.0]), usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST });
        let (part, whole) = (number(1.0), number(1.0));
        let shapes = shapes().iter().map(|s| (d.create_buffer_init(&wgpu::util::BufferInitDescriptor { label: None, contents: bytes(s), usage: wgpu::BufferUsages::VERTEX }), s.len() as u32 / 10)).collect();
        Self { sky, solid, glow, eye, group, shapes, target: None, id: None, copies, add, end, part, whole, window, device, queue }
    }

    fn resize(&mut self, size: [u32; 2]) {
        let d = &self.device;
        let make = |format, count, usage| {
            d.create_texture(&wgpu::TextureDescriptor { label: None, size: wgpu::Extent3d { width: size[0], height: size[1], depth_or_array_layers: 1 }, mip_level_count: 1, sample_count: count, dimension: wgpu::TextureDimension::D2, format, usage, view_formats: &[] })
        };
        let look = |t: &wgpu::Texture| t.create_view(&Default::default());
        let target = wgpu::TextureUsages::RENDER_ATTACHMENT;
        let read = target | wgpu::TextureUsages::TEXTURE_BINDING;
        let (done, sum) = (look(&make(FORMAT, 1, read)), look(&make(SUM, 1, read)));
        let last = make(FORMAT, 1, read | wgpu::TextureUsages::COPY_SRC);
        let shown = look(&last);
        if let Some(w) = &self.window {
            let mut r = w.write();
            match self.id {
                Some(id) => r.update_egui_texture_from_wgpu_texture(d, &shown, wgpu::FilterMode::Linear, id),
                None => self.id = Some(r.register_native_texture(d, &shown, wgpu::FilterMode::Linear)),
            }
        }
        let group = |v: &wgpu::TextureView, n: &wgpu::Buffer| d.create_bind_group(&wgpu::BindGroupDescriptor { label: None, layout: &self.copies, entries: &[wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(v) }, wgpu::BindGroupEntry { binding: 1, resource: n.as_entire_binding() }] });
        let (add, end) = (group(&done, &self.part), group(&sum, &self.whole));
        self.target = Some(Target { size, color: look(&make(FORMAT, SMOOTH, target)), depth: look(&make(DEPTH, SMOOTH, target)), done, sum, last, shown, add, end });
    }

    /// The mean of some pictures, for the window. `size` in real pixels.
    pub fn draw(&mut self, list: &[Picture], size: [u32; 2]) -> Option<TextureId> {
        self.mix(list, size);
        self.id
    }

    fn mix(&mut self, list: &[Picture], size: [u32; 2]) {
        let most = self.device.limits().max_texture_dimension_2d;
        let size = size.map(|s| s.clamp(1, most));
        if self.target.as_ref().is_none_or(|t| t.size != size) {
            self.resize(size);
        }
        let t = self.target.as_ref().unwrap();
        if let [one] = list {
            return self.one(one, t, &t.shown);
        }
        self.queue.write_buffer(&self.part, 0, bytes(&[1.0 / list.len().max(1) as f32]));
        for (i, p) in list.iter().enumerate() {
            self.one(p, t, &t.done);
            self.cover(&self.add, &t.add, &t.sum, i == 0);
        }
        self.cover(&self.end, &t.end, &t.shown, true);
    }

    fn cover(&self, how: &wgpu::RenderPipeline, what: &wgpu::BindGroup, to: &wgpu::TextureView, fresh: bool) {
        let mut orders = self.device.create_command_encoder(&Default::default());
        {
            let mut pass = orders.begin_render_pass(&wgpu::RenderPassDescriptor {
                color_attachments: &[Some(wgpu::RenderPassColorAttachment { view: to, depth_slice: None, resolve_target: None, ops: wgpu::Operations { load: if fresh { wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT) } else { wgpu::LoadOp::Load }, store: wgpu::StoreOp::Store } })],
                ..Default::default()
            });
            pass.set_pipeline(how);
            pass.set_bind_group(0, what, &[]);
            pass.draw(0..3, 0..1);
        }
        self.queue.submit([orders.finish()]);
    }

    /// The same, back in memory: `see` gets the rows and how many bytes each has.
    pub fn read<R>(&mut self, list: &[Picture], size: [u32; 2], see: impl FnOnce(&[u8], usize) -> R) -> Result<R, String> {
        self.mix(list, size);
        let t = self.target.as_ref().unwrap();
        if t.size != size {
            return Err("This graphics card can't make pictures that large.".into());
        }
        let row = (size[0] * 4).next_multiple_of(256);
        let b = self.device.create_buffer(&wgpu::BufferDescriptor { label: None, size: row as u64 * size[1] as u64, usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ, mapped_at_creation: false });
        let mut orders = self.device.create_command_encoder(&Default::default());
        orders.copy_texture_to_buffer(t.last.as_image_copy(), wgpu::TexelCopyBufferInfo { buffer: &b, layout: wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(row), rows_per_image: None } }, wgpu::Extent3d { width: size[0], height: size[1], depth_or_array_layers: 1 });
        self.queue.submit([orders.finish()]);
        let (tx, rx) = std::sync::mpsc::channel();
        b.slice(..).map_async(wgpu::MapMode::Read, move |r| { let _ = tx.send(r); });
        self.device.poll(wgpu::PollType::wait_indefinitely()).map_err(|e| e.to_string())?;
        rx.recv().map_err(|e| e.to_string())?.map_err(|e| e.to_string())?;
        let out = see(&b.slice(..).get_mapped_range().map_err(|e| e.to_string())?, row as usize);
        b.unmap();
        Ok(out)
    }

    fn one(&self, p: &Picture, t: &Target, to: &wgpu::TextureView) {
        let (d, q, size) = (&self.device, &self.queue, t.size);
        let four = |v: [f32; 3], w: f32| [v[0], v[1], v[2], w];
        q.write_buffer(&self.eye, 0, bytes(&[four(p.right, p.half * size[0] as f32 / size[1] as f32), four(p.up, p.half), four(p.front, 0.0), four(SUN, 60e3), four(p.ground, 0.0)].concat()));
        // Same shapes together, so each kind is one order to the card.
        let mut bodies: Vec<&(usize, [f32; 12])> = p.bodies.iter().collect();
        bodies.sort_by_key(|b| b.0);
        let vertex = |v: &[f32]| d.create_buffer_init(&wgpu::util::BufferInitDescriptor { label: None, contents: if v.is_empty() { &[0; 48] } else { bytes(v) }, usage: wgpu::BufferUsages::VERTEX });
        let (each, glow) = (vertex(&bodies.iter().flat_map(|b| b.1).collect::<Vec<_>>()), vertex(&p.glow));
        let mut orders = d.create_command_encoder(&Default::default());
        {
            let mut pass = orders.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("world"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment { view: &t.color, depth_slice: None, resolve_target: Some(to), ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::BLACK), store: wgpu::StoreOp::Discard } })],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment { view: &t.depth, depth_ops: Some(wgpu::Operations { load: wgpu::LoadOp::Clear(0.0), store: wgpu::StoreOp::Discard }), stencil_ops: None }),
                ..Default::default()
            });
            pass.set_bind_group(0, &self.group, &[]);
            pass.set_pipeline(&self.sky);
            pass.draw(0..3, 0..1);
            pass.set_pipeline(&self.solid);
            pass.set_vertex_buffer(1, each.slice(..));
            let mut from = 0;
            for same in bodies.chunk_by(|a, b| a.0 == b.0) {
                let (shape, corners) = &self.shapes[same[0].0];
                pass.set_vertex_buffer(0, shape.slice(..));
                pass.draw(0..*corners, from..from + same.len() as u32);
                from += same.len() as u32;
            }
            pass.set_pipeline(&self.glow);
            pass.set_vertex_buffer(0, glow.slice(..));
            pass.draw(0..p.glow.len() as u32 / 10, 0..1);
        }
        q.submit([orders.finish()]);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::export::{start, Job, Progress};
    use std::sync::atomic::Ordering::Relaxed;
    use sortiescope::{facts::story, fight::study, film::direct, sample};

    /// Needs a graphics card: cargo test --bins film_on_disk -- --ignored
    #[test]
    #[ignore]
    fn film_on_disk() {
        let i = wgpu::Instance::new(wgpu::InstanceDescriptor { backends: wgpu::Backends::DX12, ..wgpu::InstanceDescriptor::new_without_display_handle() });
        let a = block(i.request_adapter(&wgpu::RequestAdapterOptions { power_preference: wgpu::PowerPreference::HighPerformance, ..Default::default() })).unwrap();
        println!("{}", a.get_info().name);
        let (d, q) = block(a.request_device(&wgpu::DeviceDescriptor { required_limits: a.limits(), ..Default::default() })).unwrap();
        let g = Gpu::new(d, q, None);
        let f = sample::flight();
        let s = story(&f);
        let y = study(&f, &s);
        let shot = sortiescope::film::Shot { from: 133.5, until: 135.5, ..direct(&f, &s, &y, true, false, false).remove(1) };
        let path = |n: &str| std::path::PathBuf::from(format!("target/look/{n}.mp4"));
        let (wide, tall, never) = (path("wide"), path("tall"), path("never"));
        [&wide, &tall, &never].into_iter().for_each(|p| drop(std::fs::remove_file(p)));
        let job = |films| Job { flight: Arc::new(f.clone()), study: y.clone(), shots: vec![shot.clone()], films, rate: 30 };
        let done = |p: &Progress| loop {
            if let Some(r) = p.end.lock().unwrap().clone() {
                break r;
            }
            std::thread::sleep(std::time::Duration::from_millis(20));
        };
        let t = std::time::Instant::now();
        let p = start(g.beside(), job(vec![(wide.clone(), [1920, 1080]), (tall.clone(), [1080, 1920])]));
        assert_eq!(done(&p), Ok(()));
        let n = p.done.load(Relaxed);
        assert!(n == p.all.load(Relaxed) && wide.metadata().unwrap().len() > 200_000 && tall.metadata().unwrap().len() > 200_000);
        println!("{n} pictures, {:.0} ms each", t.elapsed().as_secs_f64() / n as f64 * 1e3);
        // Stopped halfway: nothing is left behind, and an older film stays as it was.
        std::fs::write(&never, "older").unwrap();
        let p = start(g.beside(), job(vec![(never.clone(), [3840, 2160])]));
        while p.done.load(Relaxed) < 5 && p.end.lock().unwrap().is_none() {
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        p.stop.store(true, Relaxed);
        assert_eq!(done(&p), Err("Stopped.".into()));
        assert!(std::fs::read(&never).unwrap() == b"older" && !path("never.unfinished").exists());
        let _ = std::fs::remove_file(&never);
    }

    fn block<T>(f: impl std::future::Future<Output = T>) -> T {
        let mut f = std::pin::pin!(f);
        let mut c = std::task::Context::from_waker(std::task::Waker::noop());
        loop {
            if let std::task::Poll::Ready(v) = f.as_mut().poll(&mut c) {
                return v;
            }
            std::thread::yield_now();
        }
    }
}
