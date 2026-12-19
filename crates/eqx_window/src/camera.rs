use bytemuck::{Pod, Zeroable};
use eqx_utils::input::{KeyCode, KeyboardState};
use glam::{Mat4, Vec3};

pub struct Camera {
    pub pos: Vec3,
    pub target: Vec3,
    pub up: Vec3,
    pub aspect: f32,
    pub fov: f32,
    pub near_clip: f32,
    pub far_clip: f32,
}

impl Camera {
    fn view_projection_matrix(&self) -> Mat4 {
        #[rustfmt::skip]
        pub const OPENGL_TO_WGPU_MATRIX: glam::Mat4 = glam::Mat4::from_cols(
            glam::Vec4::new(1.0, 0.0, 0.0, 0.0),
            glam::Vec4::new(0.0, 1.0, 0.0, 0.0),
            glam::Vec4::new(0.0, 0.0, 0.5, 0.0),
            glam::Vec4::new(0.0, 0.0, 0.5, 1.0),
        );

        let view = Mat4::look_at_rh(self.pos, self.target, self.up);
        let projection = Mat4::perspective_rh(self.fov, self.aspect, self.near_clip, self.far_clip);

        OPENGL_TO_WGPU_MATRIX * projection * view
    }
}

// Refrain from switching to encase: deriving `ShaderType` using `impl_matrix!` is very hard to use
#[repr(C)]
#[derive(Copy, Clone, Debug, Pod, Zeroable)]
pub struct CameraUniform {
    view_proj: [[f32; 4]; 4],
}

impl CameraUniform {
    pub fn new() -> Self {
        Self {
            view_proj: Mat4::IDENTITY.to_cols_array_2d(),
        }
    }

    pub fn update_view_proj(&mut self, camera: &Camera) {
        self.view_proj = camera.view_projection_matrix().to_cols_array_2d();
    }
}

pub struct CameraController {
    pub speed: f32,
}

impl CameraController {
    pub fn new(speed: f32) -> Self {
        Self { speed }
    }

    pub fn update_camera(&self, camera: &mut Camera, keyboard: &KeyboardState) {
        let forward = camera.target - camera.pos;
        let forward_norm = forward.normalize();
        let forward_mag = forward.length();

        let forward_pressed =
            keyboard.is_pressed(KeyCode::KeyW) || keyboard.is_pressed(KeyCode::ArrowUp);

        let backward_pressed =
            keyboard.is_pressed(KeyCode::KeyS) || keyboard.is_pressed(KeyCode::ArrowDown);

        let right_pressed =
            keyboard.is_pressed(KeyCode::KeyD) || keyboard.is_pressed(KeyCode::ArrowRight);

        let left_pressed =
            keyboard.is_pressed(KeyCode::KeyA) || keyboard.is_pressed(KeyCode::ArrowLeft);

        // Prevents glitching when the camera gets too close to the
        // center of the scene.
        if forward_pressed && forward_mag > self.speed {
            camera.pos += forward_norm * self.speed;
        }
        if backward_pressed {
            camera.pos -= forward_norm * self.speed;
        }

        let right = forward_norm.cross(camera.up);

        // Redo radius calc in case the forward/backward is pressed.
        let forward = camera.target - camera.pos;
        let forward_mag = forward.length();

        if right_pressed {
            // Rescale the distance between the target and the eye so
            // that it doesn't change. The eye, therefore, still
            // lies on the circle made by the target and eye.
            camera.pos = camera.target - (forward + right * self.speed).normalize() * forward_mag;
        }
        if left_pressed {
            camera.pos = camera.target - (forward - right * self.speed).normalize() * forward_mag;
        }
    }
}

#[cfg(test)]
mod tests {
    use eqx_utils::input::{ButtonState, KeyboardInput};

    use super::*;

    #[test]
    fn camera_controller_moves_continuously_while_key_is_held_across_frames() {
        let mut camera = Camera {
            pos: Vec3::new(0.0, 0.0, 5.0),
            target: Vec3::ZERO,
            up: Vec3::Y,
            aspect: 16.0 / 9.0,
            fov: 45.0,
            near_clip: 0.1,
            far_clip: 100.0,
        };
        let controller = CameraController::new(0.2);
        let mut keyboard = KeyboardState::new();

        keyboard.handle_event(KeyboardInput::new(
            KeyCode::KeyW,
            ButtonState::Pressed,
            false,
        ));
        controller.update_camera(&mut camera, &keyboard);
        assert!((camera.pos.z - 4.8).abs() < 1e-5);

        keyboard.clear_transitions();
        controller.update_camera(&mut camera, &keyboard);
        assert!((camera.pos.z - 4.6).abs() < 1e-5);
    }
}
