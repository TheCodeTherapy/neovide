use std::sync::Arc;
use std::time::Instant;

use skia_safe::{
    Canvas, Paint, Rect, RuntimeEffect, Data
};

use crate::settings::Settings;

#[derive(Debug)]
pub struct ShaderUniforms {
    pub time: f32,
    pub frame: u32,
    pub mouse_x: f32,
    pub mouse_y: f32,
    pub cursor_x: f32,
    pub cursor_y: f32,
    pub resolution_x: f32,
    pub resolution_y: f32,
}

impl Default for ShaderUniforms {
    fn default() -> Self {
        Self {
            time: 0.0,
            frame: 0,
            mouse_x: 0.0,
            mouse_y: 0.0,
            cursor_x: 0.0,
            cursor_y: 0.0,
            resolution_x: 800.0,
            resolution_y: 600.0,
        }
    }
}

pub struct ShaderManager {
    background_effect: Option<RuntimeEffect>,
    uniforms: ShaderUniforms,
    start_time: Instant,
    settings: Arc<Settings>,
}

impl ShaderManager {
    pub fn new(settings: Arc<Settings>) -> Self {
        let mut manager = Self {
            background_effect: None,
            uniforms: ShaderUniforms::default(),
            start_time: Instant::now(),
            settings,
        };

        // Try to create the background shader on initialization
        manager.init_background_shader();

        manager
    }

    fn init_background_shader(&mut self) {
        // SkSL shader with uniforms support
        let sksl_source = r#"
            uniform float u_time;
            uniform int u_frame;
            uniform vec2 u_mouse;
            uniform vec2 u_cursor;
            uniform vec2 u_resolution;

            vec4 main(vec2 coord) {
                vec2 uv = coord / u_resolution;

                // Create animated colorful pattern using uniforms
                float r = sin(uv.x * 6.28 + u_time) * 0.5 + 0.5;
                float g = sin(uv.y * 6.28 + u_time * 1.1) * 0.5 + 0.5;
                float b = sin((uv.x + uv.y) * 6.28 + u_time * 0.8) * 0.5 + 0.5;

                // Add frame-based patterns
                float frame_effect = sin(float(u_frame) * 0.01) * 0.1;

                // Add mouse interaction
                vec2 mouse_uv = u_mouse / u_resolution;
                float mouse_dist = distance(uv, mouse_uv);
                float mouse_effect = 1.0 - smoothstep(0.0, 0.3, mouse_dist);

                // Add cursor interaction
                vec2 cursor_uv = u_cursor / u_resolution;
                float cursor_dist = distance(uv, cursor_uv);
                float cursor_effect = 1.0 - smoothstep(0.0, 0.1, cursor_dist);

                // Combine effects
                vec3 color = vec3(r, g, b) * 0.2;
                color += mouse_effect * vec3(0.5, 0.2, 0.8);
                color += cursor_effect * vec3(1.0, 0.5, 0.0);
                color.r += frame_effect;

                return vec4(color, 0.3); // 30% alpha for blending
            }
        "#;

        match RuntimeEffect::make_for_shader(sksl_source, None) {
            Ok(effect) => {
                log::info!("Background shader with uniforms compiled successfully");
                self.background_effect = Some(effect);
            }
            Err(error) => {
                log::error!("Failed to compile background shader: {}", error);
            }
        }
    }

    fn create_uniform_data(&self) -> Data {
        // Pack uniforms into a byte array
        // Order must match the uniform declarations in the shader
        let mut data = Vec::new();

        // u_time (float)
        data.extend_from_slice(&self.uniforms.time.to_le_bytes());

        // u_frame (int)
        data.extend_from_slice(&self.uniforms.frame.to_le_bytes());

        // u_mouse (vec2)
        data.extend_from_slice(&self.uniforms.mouse_x.to_le_bytes());
        data.extend_from_slice(&self.uniforms.mouse_y.to_le_bytes());

        // u_cursor (vec2)
        data.extend_from_slice(&self.uniforms.cursor_x.to_le_bytes());
        data.extend_from_slice(&self.uniforms.cursor_y.to_le_bytes());

        // u_resolution (vec2)
        data.extend_from_slice(&self.uniforms.resolution_x.to_le_bytes());
        data.extend_from_slice(&self.uniforms.resolution_y.to_le_bytes());

        Data::new_copy(&data)
    }

    pub fn update_time(&mut self) {
        self.uniforms.time = self.start_time.elapsed().as_secs_f32();
    }

    pub fn update_frame(&mut self) {
        self.uniforms.frame = self.uniforms.frame.wrapping_add(1);
    }

    /// Update mouse position for shader uniforms
    /// This should be called from window mouse move events
    pub fn update_mouse_position(&mut self, x: f32, y: f32) {
        self.uniforms.mouse_x = x;
        self.uniforms.mouse_y = y;
    }

    pub fn update_cursor_position(&mut self, x: f32, y: f32) {
        self.uniforms.cursor_x = x;
        self.uniforms.cursor_y = y;
    }

    pub fn update_resolution(&mut self, width: f32, height: f32) {
        self.uniforms.resolution_x = width;
        self.uniforms.resolution_y = height;
    }

    pub fn has_background_shader(&self) -> bool {
        self.background_effect.is_some()
    }

    pub fn draw_shader_background(&self, canvas: &Canvas, bounds: Rect) {
        if let Some(effect) = &self.background_effect {
            log::info!("Drawing shader background with bounds: {:?}", bounds);

            // Create shader with current uniform data
            let uniform_data = self.create_uniform_data();
            if let Some(shader) = effect.make_shader(uniform_data, &[], None) {
                let mut paint = Paint::default();
                paint.set_shader(Some(shader));
                paint.set_blend_mode(skia_safe::BlendMode::Screen);
                canvas.draw_rect(bounds, &paint);
                log::info!("Shader background drawn with uniforms: {:?}", self.uniforms);
            } else {
                log::error!("Failed to create shader with uniforms");
            }
        } else {
            log::warn!("No background shader effect available for drawing");
        }
    }

    /// Returns true if the shader system needs continuous rendering updates
    pub fn should_render_continuously(&self) -> bool {
        use crate::renderer::RendererSettings;
        let renderer_settings = self.settings.get::<RendererSettings>();
        renderer_settings.shader_background_enabled
            && renderer_settings.shader_continuous_update
            && self.has_background_shader()
    }

    /// Handles complete background rendering - either shader or default
    /// Returns true if shader was used, false if default background was used
    pub fn render_background(
        &mut self,
        canvas: &Canvas,
        default_background: skia_safe::Color,
        cursor_pos: Option<(f32, f32)>,
        mouse_pos: Option<(f32, f32)>
    ) -> bool {
        use crate::renderer::RendererSettings;
        let renderer_settings = self.settings.get::<RendererSettings>();

        if renderer_settings.shader_background_enabled && self.has_background_shader() {
            log::info!("Shader background is enabled and available");

            // Update shader uniforms before drawing
            self.update_time();
            self.update_frame();

            // Get canvas bounds for resolution uniform
            let canvas_bounds = canvas.local_clip_bounds();
            if let Some(bounds) = canvas_bounds {
                self.update_resolution(bounds.width(), bounds.height());
            } else {
                self.update_resolution(1920.0, 1080.0);
            }

            // Update cursor position if provided
            if let Some((x, y)) = cursor_pos {
                self.update_cursor_position(x, y);
            }

            // Update mouse position if provided
            if let Some((x, y)) = mouse_pos {
                self.update_mouse_position(x, y);
            }

            // Clear with black first, then draw shader
            canvas.clear(skia_safe::Color::BLACK);

            // Draw the shader background
            if let Some(bounds) = canvas_bounds {
                log::info!("Using canvas bounds: {:?}", bounds);
                self.draw_shader_background(canvas, bounds);
            } else {
                // Fallback to a reasonable size
                let bounds = skia_safe::Rect::from_wh(1920.0, 1080.0);
                log::info!("Using fallback bounds: {:?}", bounds);
                self.draw_shader_background(canvas, bounds);
            }
            true
        } else {
            log::info!("Using default background (shader disabled or unavailable)");
            canvas.clear(default_background);
            false
        }
    }

    pub fn reload_shaders(&mut self) {
        self.init_background_shader();
    }
}
