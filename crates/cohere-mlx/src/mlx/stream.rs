//! MLX stream, device initialisation, and Metal buffer cache management.

use std::sync::OnceLock;

use super::ffi::{self, mlx_device, mlx_device_type, mlx_stream};

struct MlxContext {
    stream: mlx_stream,
    #[allow(dead_code)]
    device: mlx_device,
}

unsafe impl Send for MlxContext {}
unsafe impl Sync for MlxContext {}

static CONTEXT: OnceLock<MlxContext> = OnceLock::new();

/// Keep MLX's reusable buffer pool bounded (512 MB) so variable-length audio
/// chunks don't balloon memory while avoiding full `clear_cache()` stalls.
const DEFAULT_CACHE_LIMIT: usize = 512 * 1024 * 1024;

pub fn init_mlx(use_gpu: bool) {
    CONTEXT.get_or_init(|| {
        let device_type = if use_gpu {
            mlx_device_type::MLX_GPU
        } else {
            mlx_device_type::MLX_CPU
        };
        let device = unsafe { ffi::mlx_device_new_type(device_type, 0) };
        unsafe { ffi::mlx_set_default_device(device) };

        let mut stream: mlx_stream = std::ptr::null_mut();
        unsafe { ffi::mlx_get_default_stream(&mut stream, device) };

        let mut prev = 0usize;
        unsafe { ffi::mlx_set_cache_limit(&mut prev, DEFAULT_CACHE_LIMIT) };

        MlxContext { stream, device }
    });
}

pub fn default_stream() -> mlx_stream {
    CONTEXT
        .get()
        .expect("MLX not initialised — call init_mlx() before using arrays")
        .stream
}

pub fn synchronize() {
    if let Some(ctx) = CONTEXT.get() {
        unsafe { ffi::mlx_synchronize(ctx.stream) };
    }
}

pub fn trim_cache(limit: usize) {
    let mut cached = 0usize;
    unsafe { ffi::mlx_get_cache_memory(&mut cached) };
    if cached > limit {
        unsafe { ffi::mlx_clear_cache() };
    }
}
