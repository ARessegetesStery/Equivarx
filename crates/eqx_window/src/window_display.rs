use crate::camera::{Camera, CameraController, CameraUniform};
use crate::events::WindowResized;
use crate::primitives::{
    Instance, InstanceRaw, Model, ModelRender, ModelVertex, Vertex, NUM_INSTANCES_PER_ROW,
    TEST_INDICES, TEST_VERTICES,
};
use crate::resource::{file_name_to_path, load_model, load_texture};
use crate::texture::{self, Texture};
use crate::window_runner::PrimaryWindow;
use eqx_core::prelude::{AppContext, AppExit, EventTracker, IoRuntime, Module};
use eqx_utils::{input::KeyboardState, shader_src_from};

use glam::{Quat, Vec3};
use std::num::NonZeroU8;
use std::sync::Arc;
use wgpu::util::{BufferInitDescriptor, DeviceExt};
use wgpu::{BindGroupLayoutDescriptor, Trace};
use winit::window::Window as WInitWindow;

const VS_MAIN: &str = "vs_main";
const FS_MAIN: &str = "fs_main";

struct State {
    // rendering pipeline
    surface: wgpu::Surface<'static>,
    device: wgpu::Device,
    queue: wgpu::Queue,
    config: wgpu::SurfaceConfiguration,
    render_pipeline: wgpu::RenderPipeline,
    // buffer
    #[expect(dead_code, reason = "test geometry, unused while render draws `model`")]
    vertex_buffer: wgpu::Buffer,
    #[expect(dead_code, reason = "test geometry, unused while render draws `model`")]
    index_buffer: wgpu::Buffer,
    camera_buffer: wgpu::Buffer,
    depth_texture: Texture,
    // bind groups
    camera_bind_group: wgpu::BindGroup,
    #[expect(dead_code, reason = "test texture, unused while render draws `model`")]
    texture_bind_group: wgpu::BindGroup,
    // camera & misc
    camera: Camera,
    camera_uniform: CameraUniform,
    camera_controller: CameraController,
    // instances
    instances: Vec<Instance>,
    instance_buffer: wgpu::Buffer,
    // models
    model: Model,
}

impl State {
    /// Accepts only mesh with counter-clockwise winding
    async fn new(window: Arc<WInitWindow>) -> State {
        let size = window.inner_size();

        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor {
            backends: wgpu::Backends::PRIMARY,
            ..wgpu::InstanceDescriptor::new_without_display_handle()
        });

        let surface = instance.create_surface(Arc::clone(&window)).unwrap();

        let adaptor = instance
            .request_adapter(&wgpu::RequestAdapterOptions {
                compatible_surface: Some(&surface),
                power_preference: wgpu::PowerPreference::HighPerformance,
                force_fallback_adapter: false,
                apply_limit_buckets: false,
            })
            .await
            .unwrap();

        let (device, queue) = adaptor
            .request_device(&wgpu::DeviceDescriptor {
                label: None,
                required_limits: wgpu::Limits::default(),
                required_features: wgpu::Features::default(),
                experimental_features: wgpu::ExperimentalFeatures::disabled(),
                memory_hints: wgpu::MemoryHints::default(),
                trace: Trace::Off,
            })
            .await
            .unwrap();

        let surface_caps = surface.get_capabilities(&adaptor);

        let surface_format = surface_caps
            .formats
            .iter()
            .find(|f| f.is_srgb())
            .copied()
            .unwrap();

        let config = wgpu::SurfaceConfiguration {
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            format: surface_format,
            width: size.width,
            height: size.height,
            present_mode: surface_caps.present_modes[0],
            alpha_mode: surface_caps.alpha_modes[0],
            view_formats: vec![],
            desired_maximum_frame_latency: 1,
            color_space: wgpu::SurfaceColorSpace::Auto,
        };
        if config.width > 0 && config.height > 0 {
            surface.configure(&device, &config);
        }

        let rel_texture_path = "texture/test_tree.png";
        let texture = load_texture(
            file_name_to_path(rel_texture_path).unwrap().as_path(),
            "test_tree",
            &device,
            &queue,
        )
        .await
        .unwrap();

        let texture_bind_group_layout =
            device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                label: Some("TextureBindGroupLayout"),
                entries: &[
                    wgpu::BindGroupLayoutEntry {
                        binding: 0,
                        visibility: wgpu::ShaderStages::FRAGMENT,
                        ty: wgpu::BindingType::Texture {
                            multisampled: false,
                            view_dimension: wgpu::TextureViewDimension::D2,
                            sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        },
                        count: None,
                    },
                    wgpu::BindGroupLayoutEntry {
                        binding: 1,
                        visibility: wgpu::ShaderStages::FRAGMENT,
                        // This should match the filterable field of the
                        // corresponding Texture entry above.
                        ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                        count: None,
                    },
                ],
            });
        let texture_bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("TextureBindGroup"),
            layout: &texture_bind_group_layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(&texture.view),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::Sampler(&texture.sampler),
                },
            ],
        });

        let aspect = if config.width == 0 || config.height == 0 {
            1.0
        } else {
            config.width as f32 / config.height as f32
        };

        let camera = Camera {
            pos: Vec3::new(0.0, 1.0, 2.0),
            target: Vec3::new(0.0, 0.0, 0.0),
            up: Vec3::new(0.0, 1.0, 0.0),
            aspect,
            fov: 45.0,
            near_clip: 0.1,
            far_clip: 100.0,
        };

        let mut camera_uniform = CameraUniform::new();
        camera_uniform.update_view_proj(&camera);
        let camera_buffer = device.create_buffer_init(&BufferInitDescriptor {
            label: Some("CameraBuffer"),
            contents: bytemuck::cast_slice(&[camera_uniform]),
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        });

        let camera_bind_group_layout =
            device.create_bind_group_layout(&BindGroupLayoutDescriptor {
                label: Some("CameraBindGroupLayout"),
                entries: &[wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::VERTEX,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                }],
            });

        let camera_bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("CameraBindGroup"),
            layout: &camera_bind_group_layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: camera_buffer.as_entire_binding(),
            }],
        });

        let camera_controller = CameraController::new(0.2);

        let shader_str = shader_src_from!("trig/shader");

        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("TrigShader"),
            source: wgpu::ShaderSource::Wgsl(shader_str.as_str().into()),
        });

        let depth_texture = Texture::create_depth_texture(&device, &config, "DepthTexture");

        let render_pipeline_layout =
            device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: Some("RenderPipelineLayout"),
                bind_group_layouts: &[
                    Some(&texture_bind_group_layout),
                    Some(&camera_bind_group_layout),
                ],
                immediate_size: 0,
            });

        let render_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("RenderPipeline"),
            layout: Some(&render_pipeline_layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some(VS_MAIN),
                buffers: &[
                    Some(ModelVertex::descriptor()),
                    Some(InstanceRaw::descriptor()),
                ],
                compilation_options: wgpu::PipelineCompilationOptions::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some(FS_MAIN),
                targets: &[Some(wgpu::ColorTargetState {
                    format: config.format,
                    blend: Some(wgpu::BlendState::REPLACE),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
                compilation_options: wgpu::PipelineCompilationOptions::default(),
            }),
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::TriangleList,
                strip_index_format: None,
                front_face: wgpu::FrontFace::Ccw,
                cull_mode: Some(wgpu::Face::Back),
                polygon_mode: wgpu::PolygonMode::Fill,
                unclipped_depth: false,
                conservative: false,
            },
            depth_stencil: Some(wgpu::DepthStencilState {
                format: texture::Texture::DEPTH_FORMAT,
                depth_write_enabled: Some(true),
                depth_compare: Some(wgpu::CompareFunction::Less),
                stencil: wgpu::StencilState::default(),
                bias: wgpu::DepthBiasState::default(),
            }),
            multisample: wgpu::MultisampleState {
                count: 1,                         // TODO: check multi-sampling
                mask: !0,                         // enable all the mask bits
                alpha_to_coverage_enabled: false, // TODO: check anti-aliasing
            },
            multiview_mask: None,
            cache: None,
        });

        let vertex_buffer = device.create_buffer_init(&BufferInitDescriptor {
            label: Some("VertexBuffer"),
            contents: bytemuck::cast_slice(TEST_VERTICES),
            usage: wgpu::BufferUsages::VERTEX,
        });

        let index_buffer = device.create_buffer_init(&BufferInitDescriptor {
            label: Some("IndexBuffer"),
            contents: bytemuck::cast_slice(TEST_INDICES),
            usage: wgpu::BufferUsages::INDEX,
        });

        const SPACE_BETWEEN: f32 = 3.0;
        let instances = (0..NUM_INSTANCES_PER_ROW)
            .flat_map(|z| {
                (0..NUM_INSTANCES_PER_ROW).map(move |x| {
                    let x = SPACE_BETWEEN * (x as f32 - NUM_INSTANCES_PER_ROW as f32 / 2.0);
                    let y = 0.0;
                    let z = SPACE_BETWEEN * (z as f32 - NUM_INSTANCES_PER_ROW as f32 / 2.0);
                    let position = Vec3::new(x, y, z);

                    let rotation = if position == Vec3::ZERO {
                        // this is needed so an object at (0, 0, 0) won't get scaled to zero
                        // as Quaternions can affect scale if they're not created correctly
                        Quat::from_axis_angle(Vec3::Z, 0.0)
                    } else {
                        Quat::from_axis_angle(position.normalize(), 45.0)
                    };

                    Instance { position, rotation }
                })
            })
            .collect::<Vec<_>>();

        let instance_data = instances.iter().map(Instance::to_raw).collect::<Vec<_>>();

        let instance_buffer = device.create_buffer_init(&BufferInitDescriptor {
            label: Some("InstanceBuffer"),
            contents: bytemuck::cast_slice(&instance_data),
            usage: wgpu::BufferUsages::VERTEX,
        });

        let obj_model = load_model("cube/cube.obj", &device, &queue, &texture_bind_group_layout)
            .await
            .unwrap();

        Self {
            surface,
            device,
            queue,
            config,
            render_pipeline,
            vertex_buffer,
            index_buffer,
            camera_buffer,
            depth_texture,
            camera_bind_group,
            texture_bind_group,
            camera,
            camera_uniform,
            camera_controller,
            instances,
            instance_buffer,
            model: obj_model,
        }
    }

    fn reconfigure_surface(&mut self) {
        if self.config.width > 0 && self.config.height > 0 {
            self.surface.configure(&self.device, &self.config);
        }
    }

    fn resize(&mut self, width: u32, height: u32) {
        if width == 0 || height == 0 {
            self.config.width = 0;
            self.config.height = 0;
            return;
        }
        self.config.width = width;
        self.config.height = height;
        self.camera.aspect = width as f32 / height as f32;
        self.reconfigure_surface();
        self.depth_texture =
            Texture::create_depth_texture(&self.device, &self.config, "DepthTexture");
    }

    fn update(&mut self, keyboard: &KeyboardState) {
        self.camera_controller
            .update_camera(&mut self.camera, keyboard);
    }

    fn render(&mut self, io: &IoRuntime) -> Result<(), String> {
        if self.config.width == 0 || self.config.height == 0 {
            return Ok(());
        }
        // Scope surface acquisition so wgpu validation errors surface as
        // CurrentSurfaceTexture::Validation -> AppExit::Error rather than
        // panicking via the default uncaptured error handler. Full surface
        // recreation on Lost and broader GPU error policy belong to Stage 0 C1.
        let validation_scope = self.device.push_error_scope(wgpu::ErrorFilter::Validation);
        let current_texture = self.surface.get_current_texture();
        let (output, suboptimal) = match current_texture {
            wgpu::CurrentSurfaceTexture::Success(output) => {
                drop(validation_scope);
                (output, false)
            }
            wgpu::CurrentSurfaceTexture::Suboptimal(output) => {
                drop(validation_scope);
                (output, true)
            }
            wgpu::CurrentSurfaceTexture::Timeout | wgpu::CurrentSurfaceTexture::Occluded => {
                drop(validation_scope);
                return Ok(());
            }
            wgpu::CurrentSurfaceTexture::Outdated => {
                drop(validation_scope);
                self.reconfigure_surface();
                return Ok(());
            }
            wgpu::CurrentSurfaceTexture::Lost => {
                drop(validation_scope);
                return Err("surface lost (recreation deferred to Stage 0 C1)".to_owned());
            }
            wgpu::CurrentSurfaceTexture::Validation => {
                let detail = io.block_on(validation_scope.pop());
                return Err(match detail {
                    Some(err) => format!("surface validation error: {err}"),
                    None => "surface validation error".to_owned(),
                });
            }
        };

        // Upload camera uniform only after acquiring a frame that will be
        // submitted, avoiding unbounded pending write_buffer staging allocations
        // when frames are skipped.
        self.camera_uniform.update_view_proj(&self.camera);
        self.queue.write_buffer(
            &self.camera_buffer,
            0,
            bytemuck::cast_slice(&[self.camera_uniform]),
        );

        let view = output
            .texture
            .create_view(&wgpu::TextureViewDescriptor::default());

        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("RenderCmdEncoder"),
            });

        {
            let mut render_pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("RenderPass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color {
                            r: 0.2,
                            g: 0.4,
                            b: 0.5,
                            a: 1.0,
                        }),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: &self.depth_texture.view,
                    depth_ops: Some(wgpu::Operations {
                        load: wgpu::LoadOp::Clear(1.0),
                        store: wgpu::StoreOp::Store,
                    }),
                    stencil_ops: None,
                }),
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });

            render_pass.set_pipeline(&self.render_pipeline);
            render_pass.set_vertex_buffer(1, self.instance_buffer.slice(..));

            render_pass.render_model_instanced(
                &self.model,
                &self.camera_bind_group,
                0..self.instances.len() as u32,
            );
        }

        self.queue.submit(std::iter::once(encoder.finish()));
        self.queue.present(output);

        if suboptimal {
            self.reconfigure_surface();
        }

        Ok(())
    }
}

/// Non-blocking display module that renders the stand-in scene into the
/// primary window provided by [`crate::WindowRunner`].
#[derive(Default)]
pub struct WindowDisplay {
    state: Option<State>,
    resize_tracker: EventTracker<WindowResized>,
}

impl Module for WindowDisplay {
    fn init(&mut self, ctx: &mut AppContext) {
        let Some(primary) = ctx.resource::<PrimaryWindow>() else {
            log::error!(
                "WindowDisplay requires a windowed runner (PrimaryWindow resource missing)"
            );
            ctx.send_event(AppExit::Error(NonZeroU8::MIN));
            return;
        };
        let window = Arc::clone(primary.winit_window());
        let state = ctx.io().block_on(State::new(window));
        self.state = Some(state);
    }

    fn update(&mut self, ctx: &mut AppContext) {
        let Some(state) = self.state.as_mut() else {
            return;
        };

        let resizes = ctx.collect_events(&mut self.resize_tracker);
        if let Some(&last_resize) = resizes.last() {
            state.resize(last_resize.width, last_resize.height);
        }

        if let Some(keyboard) = ctx.resource::<KeyboardState>() {
            state.update(keyboard);
        }

        if let Err(err) = state.render(ctx.io()) {
            log::error!("Render error: {err}");
            ctx.send_event(AppExit::Error(NonZeroU8::MIN));
        }
    }

    fn shutdown(&mut self, _ctx: &mut AppContext) {
        self.state = None;
    }
}
