//! Zero-bloat SafeTensors → MLX loader.
//!
//! Keeps tensors in their compact stored dtype (BF16) without ever materializing
//! a full FP32 copy of the 4.3 GB checkpoint. Modules pull FP16 or FP32 views
//! and all final weight tensors are evaluated in chunks of 64 via `eval_all`.

use std::collections::HashMap;
use std::path::Path;

use anyhow::{Context, Result};
use safetensors::SafeTensors;

use super::array::{eval_all, Array};
use super::ffi::mlx_dtype;
use super::ops;

pub struct MlxWeights {
    tensors: HashMap<String, Array>,
}

impl MlxWeights {
    /// Load SafeTensors directly into compact MLX arrays (stored dtype, no FP32 expansion).
    pub fn load_native(path: impl AsRef<Path>) -> Result<Self> {
        let file = std::fs::File::open(path.as_ref())
            .with_context(|| format!("Cannot read safetensors at {:?}", path.as_ref()))?;
        let data = unsafe { memmap2::Mmap::map(&file) }
            .with_context(|| format!("Cannot map safetensors at {:?}", path.as_ref()))?;

        let st = SafeTensors::deserialize(&data)?;
        let mut tensors = HashMap::with_capacity(st.len());

        for (name, view) in st.tensors() {
            let shape: Vec<i32> = view.shape().iter().map(|&d| d as i32).collect();
            let stored = match view.dtype() {
                safetensors::Dtype::BF16 => mlx_dtype::MLX_BFLOAT16,
                safetensors::Dtype::F16 => mlx_dtype::MLX_FLOAT16,
                safetensors::Dtype::F32 => mlx_dtype::MLX_FLOAT32,
                _ => continue,
            };
            let arr = Array::from_bytes(view.data(), &shape, stored);
            tensors.insert(name, arr);
        }

        Ok(Self { tensors })
    }

    pub fn get_raw(&self, name: &str) -> Result<&Array> {
        self.tensors
            .get(name)
            .with_context(|| format!("Missing weight: '{name}'"))
    }

    pub fn get_f16(&self, name: &str) -> Result<Array> {
        Ok(ops::to_f16(self.get_raw(name)?))
    }

    pub fn get_f32(&self, name: &str) -> Result<Array> {
        Ok(ops::to_f32(self.get_raw(name)?))
    }

    pub fn contains(&self, name: &str) -> bool {
        self.tensors.contains_key(name)
    }
}

/// Evaluate a slice of arrays in bounded batches of 64 to keep peak memory tight.
pub fn eval_batched(arrays: &[&Array]) {
    for chunk in arrays.chunks(64) {
        eval_all(chunk);
    }
}
