//! Dibuja el vídeo de libmpv en una textura propia y la copia al fondo de la ventana.
//!
//! La textura intermedia evita volver a procesar el fotograma cada vez que se repinta la interfaz.

use eframe::egui::PaintCallbackInfo;
use eframe::egui_glow::Painter;
use eframe::glow::{self, HasContext as _};
use ferroplay::mpv::RenderContext;
use std::sync::Arc;

pub struct VideoSurface {
    gl: Arc<glow::Context>,
    render: RenderContext,
    fbo: glow::Framebuffer,
    texture: glow::Texture,
    size: (i32, i32),
}

impl VideoSurface {
    /// Requiere el contexto OpenGL activo.
    pub fn new(gl: Arc<glow::Context>, render: RenderContext) -> Result<Self, String> {
        let (fbo, texture) = unsafe { (gl.create_framebuffer()?, gl.create_texture()?) };
        Ok(Self { gl, render, fbo, texture, size: (0, 0) })
    }

    fn resize(&mut self, w: i32, h: i32) {
        let gl = &self.gl;
        unsafe {
            gl.bind_texture(glow::TEXTURE_2D, Some(self.texture));
            gl.tex_image_2d(
                glow::TEXTURE_2D,
                0,
                glow::RGBA8 as i32,
                w,
                h,
                0,
                glow::RGBA,
                glow::UNSIGNED_BYTE,
                glow::PixelUnpackData::Slice(None),
            );
            gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_MIN_FILTER, glow::LINEAR as i32);
            gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_MAG_FILTER, glow::LINEAR as i32);
            gl.bind_texture(glow::TEXTURE_2D, None);
            gl.bind_framebuffer(glow::FRAMEBUFFER, Some(self.fbo));
            let attachment = glow::COLOR_ATTACHMENT0;
            gl.framebuffer_texture_2d(glow::FRAMEBUFFER, attachment, glow::TEXTURE_2D, Some(self.texture), 0);
        }
        self.size = (w, h);
    }

    pub fn paint(&mut self, info: &PaintCallbackInfo, painter: &Painter) {
        let view = info.viewport_in_pixels();
        let (w, h) = (view.width_px, view.height_px);
        if w <= 0 || h <= 0 {
            return;
        }
        // Siempre hay que consultar el estado, aunque vayamos a dibujar igualmente.
        let new_frame = self.render.has_new_frame();
        let resized = self.size != (w, h);
        let gl = Arc::clone(&self.gl);

        if new_frame || resized {
            // libmpv espera el estado por defecto de OpenGL; egui restaura el suyo al terminar.
            unsafe {
                gl.disable(glow::SCISSOR_TEST);
                gl.disable(glow::BLEND);
                gl.disable(glow::FRAMEBUFFER_SRGB);
                gl.use_program(None);
                gl.bind_vertex_array(None);
                gl.bind_buffer(glow::ARRAY_BUFFER, None);
                gl.active_texture(glow::TEXTURE0);
                gl.bind_texture(glow::TEXTURE_2D, None);
                gl.pixel_store_i32(glow::UNPACK_ALIGNMENT, 4);
            }
            if resized {
                self.resize(w, h);
            }
            if let Err(e) = self.render.render(self.fbo.0.get() as i32, w, h, glow::RGBA8 as i32) {
                eprintln!("Error al dibujar el vídeo: {e}");
            }
        }

        unsafe {
            let target = painter.intermediate_fbo();
            gl.disable(glow::SCISSOR_TEST);
            gl.disable(glow::FRAMEBUFFER_SRGB);
            gl.bind_framebuffer(glow::READ_FRAMEBUFFER, Some(self.fbo));
            gl.bind_framebuffer(glow::DRAW_FRAMEBUFFER, target);
            let (x, y) = (view.left_px, view.from_bottom_px);
            gl.blit_framebuffer(0, 0, w, h, x, y, x + w, y + h, glow::COLOR_BUFFER_BIT, glow::NEAREST);
            gl.bind_framebuffer(glow::FRAMEBUFFER, target);
        }
    }
}

impl Drop for VideoSurface {
    fn drop(&mut self) {
        unsafe {
            self.gl.delete_framebuffer(self.fbo);
            self.gl.delete_texture(self.texture);
        }
    }
}
