//! Draws the part with wgpu. The egui pass has no depth buffer: the part is drawn in a picture of our own before it,
//! then copied into the view.

use crate::camera::{Camera, dot};
use crate::scene::{Hit, Scene};
use eframe::egui_wgpu::{Callback, CallbackResources, CallbackTrait, RenderState, ScreenDescriptor};
use eframe::wgpu::{self, util::DeviceExt as _};
use egui::{PaintCallbackInfo, Rect, Ui};
use std::collections::HashMap;
use std::sync::Arc;

// Colours are written as they must be shown, without conversion, like egui does.
const PICTURE: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;
const DEPTH: wgpu::TextureFormat = wgpu::TextureFormat::Depth32Float;
const SAMPLES: u32 = 4;
const UNIFORM_FLOATS: usize = 11 * 4;

struct Gpu {
    faces: wgpu::RenderPipeline,
    lines: wgpu::RenderPipeline,
    copy: wgpu::RenderPipeline,
    uniforms: wgpu::Buffer,
    /// For the faces, then for the lines.
    uniforms_groups: [wgpu::BindGroup; 2],
    sampler: wgpu::Sampler,
    picture: Option<Picture>,
    part: Option<PartBuffers>,
}

struct Picture {
    size: [u32; 2],
    color: wgpu::TextureView,
    resolved: wgpu::TextureView,
    depth: wgpu::TextureView,
    group: wgpu::BindGroup,
}

struct PartBuffers {
    scene: Arc<Scene>,
    /// What these buffers light.
    selected: Vec<Hit>,
    faces: wgpu::Buffer,
    face_vertices: u32,
    lines: wgpu::Buffer,
    line_count: u32,
}

/// To call once, before the first [`paint`].
pub fn init(state: &RenderState) {
    let device = &state.device;
    let module = device.create_shader_module(wgpu::include_wgsl!("render.wgsl"));
    let pipeline = |vertex, fragment, buffers: &[Option<wgpu::VertexBufferLayout>], in_picture: bool| {
        device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some(vertex),
            layout: None,
            vertex: wgpu::VertexState {
                module: &module,
                entry_point: Some(vertex),
                buffers,
                compilation_options: Default::default(),
            },
            primitive: Default::default(),
            depth_stencil: in_picture.then(|| wgpu::DepthStencilState {
                format: DEPTH,
                depth_write_enabled: Some(true),
                depth_compare: Some(wgpu::CompareFunction::LessEqual),
                stencil: Default::default(),
                bias: Default::default(),
            }),
            multisample: wgpu::MultisampleState { count: if in_picture { SAMPLES } else { 1 }, ..Default::default() },
            fragment: Some(wgpu::FragmentState {
                module: &module,
                entry_point: Some(fragment),
                targets: &[Some(if in_picture { PICTURE } else { state.target_format }.into())],
                compilation_options: Default::default(),
            }),
            multiview_mask: None,
            cache: None,
        })
    };
    // Two points or vectors, the number of the face or edge, then 1 when it is selected.
    let layout = |step_mode| {
        Some(wgpu::VertexBufferLayout {
            array_stride: 8 * 4,
            step_mode,
            attributes: &const { wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x3, 2 => Float32, 3 => Float32] },
        })
    };
    let faces = pipeline("face_vertex", "face_color", &[layout(wgpu::VertexStepMode::Vertex)], true);
    let lines = pipeline("line_vertex", "line_color", &[layout(wgpu::VertexStepMode::Instance)], true);
    let copy = pipeline("copy_vertex", "copy_color", &[], false);
    let uniforms = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("part uniforms"),
        size: (UNIFORM_FLOATS * 4) as u64,
        usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    let group = |pipeline: &wgpu::RenderPipeline| {
        device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("part uniforms"),
            layout: &pipeline.get_bind_group_layout(0),
            entries: &[wgpu::BindGroupEntry { binding: 0, resource: uniforms.as_entire_binding() }],
        })
    };
    let gpu = Gpu {
        uniforms_groups: [group(&faces), group(&lines)],
        faces,
        lines,
        copy,
        uniforms,
        sampler: device.create_sampler(&Default::default()),
        picture: None,
        part: None,
    };
    state.renderer.write().callback_resources.insert(gpu);
}

/// `hover` is what is under the cursor, `selected` what is chosen.
pub fn paint(
    ui: &Ui,
    rect: Rect,
    scene: Option<Arc<Scene>>,
    camera: Camera,
    dark: bool,
    hover: Option<Hit>,
    selected: Vec<Hit>,
) {
    ui.painter().add(Callback::new_paint_callback(rect, Paint { rect, scene, camera, dark, hover, selected }));
}

struct Paint {
    rect: Rect,
    scene: Option<Arc<Scene>>,
    camera: Camera,
    dark: bool,
    hover: Option<Hit>,
    selected: Vec<Hit>,
}

impl CallbackTrait for Paint {
    fn prepare(
        &self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        screen: &ScreenDescriptor,
        encoder: &mut wgpu::CommandEncoder,
        resources: &mut CallbackResources,
    ) -> Vec<wgpu::CommandBuffer> {
        let Some(gpu) = resources.get_mut::<Gpu>() else { return Vec::new() };
        let largest = device.limits().max_texture_dimension_2d;
        let size = [self.rect.width(), self.rect.height()]
            .map(|s| ((s * screen.pixels_per_point).round() as u32).clamp(1, largest));
        if gpu.picture.as_ref().is_none_or(|p| p.size != size) {
            gpu.picture = Some(Picture::new(device, gpu, size));
        }
        match &self.scene {
            None => gpu.part = None,
            Some(scene)
                if gpu.part.as_ref().is_none_or(|p| !Arc::ptr_eq(&p.scene, scene) || p.selected != self.selected) =>
            {
                gpu.part = Some(PartBuffers::new(device, scene, &self.selected));
            }
            Some(_) => {}
        }
        queue.write_buffer(&gpu.uniforms, 0, &bytes(self.uniforms(size, screen.pixels_per_point)));

        let picture = gpu.picture.as_ref().expect("made above");
        let [r, g, b] = if self.dark { [0.17, 0.19, 0.23] } else { [0.87, 0.90, 0.93] };
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("part"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: &picture.color,
                resolve_target: Some(&picture.resolved),
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color { r, g, b, a: 1. }),
                    store: wgpu::StoreOp::Discard,
                },
                depth_slice: None,
            })],
            depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                view: &picture.depth,
                depth_ops: Some(wgpu::Operations { load: wgpu::LoadOp::Clear(1.), store: wgpu::StoreOp::Discard }),
                stencil_ops: None,
            }),
            ..Default::default()
        });
        if let Some(part) = &gpu.part {
            pass.set_pipeline(&gpu.faces);
            pass.set_bind_group(0, &gpu.uniforms_groups[0], &[]);
            // An empty buffer cannot be bound: a new part has no face yet.
            if part.face_vertices > 0 {
                pass.set_vertex_buffer(0, part.faces.slice(..));
                pass.draw(0..part.face_vertices, 0..1);
            }
            pass.set_pipeline(&gpu.lines);
            pass.set_bind_group(0, &gpu.uniforms_groups[1], &[]);
            if part.line_count > 0 {
                pass.set_vertex_buffer(0, part.lines.slice(..));
                pass.draw(0..6, 0..part.line_count);
            }
        }
        Vec::new()
    }

    fn paint(&self, _: PaintCallbackInfo, pass: &mut wgpu::RenderPass<'static>, resources: &CallbackResources) {
        if let Some(gpu) = resources.get::<Gpu>()
            && let Some(picture) = &gpu.picture
        {
            pass.set_pipeline(&gpu.copy);
            pass.set_bind_group(0, &picture.group, &[]);
            pass.draw(0..3, 0..1);
        }
    }
}

impl Paint {
    /// Same order as in `render.wgsl`.
    fn uniforms(&self, size: [u32; 2], pixels_per_point: f32) -> impl Iterator<Item = f32> {
        let [right, up, eye] = self.camera.axes();
        let (center, radius) = self.scene.as_ref().map_or(([0.; 3], 1.), |s| (s.center(), s.radius()));
        let target = self.camera.target;
        let off = dot(std::array::from_fn(|i| center[i] - target[i]), eye).abs();
        let [w, h] = size.map(|s| s as f32 / 2.);
        let mm = self.camera.scale / pixels_per_point;
        let face = |hit| if let Some(Hit::Face(f)) = hit { f as f32 } else { -1. };
        let edge = |hit| if let Some(Hit::Edge(e)) = hit { e as f32 } else { -1. };
        let hover = self.hover;
        let xyz = |v: [f32; 3], w| [v[0], v[1], v[2], w];
        let (part, line) =
            if self.dark { ([0.68, 0.74, 0.81], [0.06, 0.07, 0.09]) } else { ([0.72, 0.77, 0.83], [0.12, 0.14, 0.18]) };
        let all: [[f32; 4]; UNIFORM_FLOATS / 4] = [
            xyz(right, 0.),
            xyz(up, 0.),
            xyz(eye, 0.),
            xyz(target, (off + radius) * 1.05),
            [w * mm, h * mm, w, h],
            xyz(part, 1.),
            xyz(line, 1.),
            [0.36, 0.66, 1., 1.],
            [1., 0.58, 0.16, 1.],
            [face(hover), edge(hover), 0., 0.],
            [0.75 * pixels_per_point, radius * 0.004, 0., 0.],
        ];
        all.into_iter().flatten()
    }
}

impl Picture {
    fn new(device: &wgpu::Device, gpu: &Gpu, size: [u32; 2]) -> Self {
        let texture = |format, sample_count, usage| {
            let texture = device.create_texture(&wgpu::TextureDescriptor {
                label: Some("part picture"),
                size: wgpu::Extent3d { width: size[0], height: size[1], depth_or_array_layers: 1 },
                mip_level_count: 1,
                sample_count,
                dimension: wgpu::TextureDimension::D2,
                format,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT | usage,
                view_formats: &[],
            });
            texture.create_view(&Default::default())
        };
        let resolved = texture(PICTURE, 1, wgpu::TextureUsages::TEXTURE_BINDING);
        let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("part picture"),
            layout: &gpu.copy.get_bind_group_layout(0),
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(&resolved) },
                wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::Sampler(&gpu.sampler) },
            ],
        });
        let none = wgpu::TextureUsages::empty();
        Self { size, color: texture(PICTURE, SAMPLES, none), depth: texture(DEPTH, SAMPLES, none), resolved, group }
    }
}

impl PartBuffers {
    fn new(device: &wgpu::Device, scene: &Arc<Scene>, selected: &[Hit]) -> Self {
        let mesh = &scene.mesh;
        // Normals are shared inside a face, for smooth cylinders, but not across its edges.
        let mut normals: HashMap<(u32, u32), [f32; 3]> = HashMap::new();
        let corners = || mesh.triangles.iter().zip(&mesh.triangle_faces);
        for (triangle, face) in corners() {
            let [a, b, c] = triangle.map(|i| mesh.positions[i as usize]);
            let (v, w): ([f32; 3], [f32; 3]) =
                (std::array::from_fn(|i| b[i] - a[i]), std::array::from_fn(|i| c[i] - a[i]));
            let normal = [v[1] * w[2] - v[2] * w[1], v[2] * w[0] - v[0] * w[2], v[0] * w[1] - v[1] * w[0]];
            for i in triangle {
                let sum = normals.entry((*i, *face)).or_default();
                (0..3).for_each(|k| sum[k] += normal[k]);
            }
        }
        // Samples just outside of a thin triangle extrapolate the normal: with unequal lengths it could turn over.
        for normal in normals.values_mut() {
            let length = normal.iter().map(|x| x * x).sum::<f32>().sqrt().max(f32::MIN_POSITIVE);
            *normal = normal.map(|x| x / length);
        }
        let vertex = |p: [f32; 3], q: [f32; 3], id: usize, hit: Hit| {
            p.into_iter().chain(q).chain([id as f32, f32::from(u8::from(selected.contains(&hit)))])
        };
        let faces = corners().flat_map(|(t, f)| t.map(|i| (i, *f)));
        let faces = faces.flat_map(|(i, f)| {
            vertex(mesh.positions[i as usize], normals[&(i, f)], f as usize, Hit::Face(f as usize))
        });
        let segments = mesh.edge_lines.iter().enumerate().filter(|(e, _)| !scene.is_seam(*e));
        let segments = segments.flat_map(|(e, line)| line.windows(2).map(move |s| (e, s[0], s[1])));
        let lines = segments
            .flat_map(|(e, a, b)| vertex(mesh.positions[a as usize], mesh.positions[b as usize], e, Hit::Edge(e)));
        let buffer = |contents: Vec<u8>| {
            let count = (contents.len() / (8 * 4)) as u32;
            let usage = wgpu::BufferUsages::VERTEX;
            let buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("part"),
                contents: &contents,
                usage,
            });
            (buffer, count)
        };
        let ((faces, face_vertices), (lines, line_count)) = (buffer(bytes(faces)), buffer(bytes(lines)));
        Self { scene: scene.clone(), selected: selected.to_vec(), faces, face_vertices, lines, line_count }
    }
}

fn bytes(values: impl Iterator<Item = f32>) -> Vec<u8> {
    values.flat_map(f32::to_ne_bytes).collect()
}
