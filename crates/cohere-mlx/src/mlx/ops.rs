//! Safe wrappers around MLX C FFI operations (including fused Metal kernels).

use std::ffi::CStr;

use super::array::Array;
use super::ffi::{self, mlx_dtype, mlx_optional_float};
use super::stream::default_stream;

const MASK_ARRAY: &CStr = c"array";
const MASK_CAUSAL: &CStr = c"causal";
const MASK_NONE: &CStr = c"";

// ---------------------------------------------------------------------------
// Linear algebra
// ---------------------------------------------------------------------------

pub fn matmul(a: &Array, b: &Array) -> Array {
    let mut res = Array::empty();
    unsafe { ffi::mlx_matmul(&mut res.ptr, a.ptr, b.ptr, default_stream()) };
    res
}

/// Fused linear layer: `x @ w.T + b` using `mlx_addmm` when possible.
pub fn linear(x: &Array, w: &Array, b: &Array) -> Array {
    let wt = transpose(w, &[1, 0]);
    let mut res = Array::empty();
    unsafe { ffi::mlx_addmm(&mut res.ptr, b.ptr, x.ptr, wt.ptr, 1.0, 1.0, default_stream()) };
    res
}

/// Bias-free linear layer: `x @ w.T`.
pub fn linear_no_bias(x: &Array, w: &Array) -> Array {
    matmul(x, &transpose(w, &[1, 0]))
}

// ---------------------------------------------------------------------------
// Dtype conversion
// ---------------------------------------------------------------------------

pub fn to_f16(a: &Array) -> Array {
    if a.dtype() == mlx_dtype::MLX_FLOAT16 {
        return a.shallow_clone();
    }
    let mut res = Array::empty();
    unsafe { ffi::mlx_astype(&mut res.ptr, a.ptr, mlx_dtype::MLX_FLOAT16, default_stream()) };
    res
}

pub fn to_f32(a: &Array) -> Array {
    if a.dtype() == mlx_dtype::MLX_FLOAT32 {
        return a.shallow_clone();
    }
    let mut res = Array::empty();
    unsafe { ffi::mlx_astype(&mut res.ptr, a.ptr, mlx_dtype::MLX_FLOAT32, default_stream()) };
    res
}

// ---------------------------------------------------------------------------
// Shape manipulation & Slicing
// ---------------------------------------------------------------------------

pub fn reshape(a: &Array, shape: &[i32]) -> Array {
    let mut res = Array::empty();
    unsafe {
        ffi::mlx_reshape(&mut res.ptr, a.ptr, shape.as_ptr(), shape.len(), default_stream())
    };
    res
}

pub fn transpose(a: &Array, axes: &[i32]) -> Array {
    let mut res = Array::empty();
    unsafe {
        ffi::mlx_transpose_axes(&mut res.ptr, a.ptr, axes.as_ptr(), axes.len(), default_stream())
    };
    res
}

pub fn contiguous(a: &Array) -> Array {
    let mut res = Array::empty();
    unsafe { ffi::mlx_contiguous(&mut res.ptr, a.ptr, false, default_stream()) };
    res
}

pub fn expand_dims(a: &Array, axes: &[i32]) -> Array {
    let mut res = Array::empty();
    if axes.len() == 1 {
        unsafe { ffi::mlx_expand_dims(&mut res.ptr, a.ptr, axes[0], default_stream()) };
    } else {
        unsafe {
            ffi::mlx_expand_dims_axes(
                &mut res.ptr,
                a.ptr,
                axes.as_ptr(),
                axes.len(),
                default_stream(),
            )
        };
    }
    res
}

pub fn slice(a: &Array, start: &[i32], stop: &[i32]) -> Array {
    let strides = [1i32; 8];
    let mut res = Array::empty();
    unsafe {
        ffi::mlx_slice(
            &mut res.ptr,
            a.ptr,
            start.as_ptr(),
            start.len(),
            stop.as_ptr(),
            stop.len(),
            strides.as_ptr(),
            start.len(),
            default_stream(),
        )
    };
    res
}

pub fn slice_update(src: &Array, update: &Array, start: &[i32], stop: &[i32]) -> Array {
    let strides = [1i32; 8];
    let mut res = Array::empty();
    unsafe {
        ffi::mlx_slice_update(
            &mut res.ptr,
            src.ptr,
            update.ptr,
            start.as_ptr(),
            start.len(),
            stop.as_ptr(),
            stop.len(),
            strides.as_ptr(),
            start.len(),
            default_stream(),
        )
    };
    res
}

pub fn cat(arrays: &[&Array], axis: i32) -> Array {
    let vec = unsafe { ffi::mlx_vector_array_new() };
    for a in arrays {
        unsafe { ffi::mlx_vector_array_append_value(vec, a.ptr) };
    }
    let mut res = Array::empty();
    unsafe { ffi::mlx_concatenate_axis(&mut res.ptr, vec, axis, default_stream()) };
    unsafe { ffi::mlx_vector_array_free(vec) };
    res
}

// ---------------------------------------------------------------------------
// Arithmetic & Activations
// ---------------------------------------------------------------------------

pub fn add(a: &Array, b: &Array) -> Array {
    let mut res = Array::empty();
    unsafe { ffi::mlx_add(&mut res.ptr, a.ptr, b.ptr, default_stream()) };
    res
}

pub fn sub(a: &Array, b: &Array) -> Array {
    let mut res = Array::empty();
    unsafe { ffi::mlx_subtract(&mut res.ptr, a.ptr, b.ptr, default_stream()) };
    res
}

pub fn mul(a: &Array, b: &Array) -> Array {
    let mut res = Array::empty();
    unsafe { ffi::mlx_multiply(&mut res.ptr, a.ptr, b.ptr, default_stream()) };
    res
}

pub fn rsqrt(a: &Array) -> Array {
    let mut res = Array::empty();
    unsafe { ffi::mlx_rsqrt(&mut res.ptr, a.ptr, default_stream()) };
    res
}

pub fn scale_f32(a: &Array, s: f32) -> Array {
    let scalar = unsafe { Array::from_ptr(ffi::mlx_array_new_float(s)) };
    mul(a, &scalar)
}

pub fn sigmoid(a: &Array) -> Array {
    let mut res = Array::empty();
    unsafe { ffi::mlx_sigmoid(&mut res.ptr, a.ptr, default_stream()) };
    res
}

pub fn silu(a: &Array) -> Array {
    mul(a, &sigmoid(a))
}

pub fn gelu(a: &Array) -> Array {
    let mut erf = Array::empty();
    unsafe {
        ffi::mlx_erf(
            &mut erf.ptr,
            scale_f32(a, std::f32::consts::FRAC_1_SQRT_2).ptr,
            default_stream(),
        )
    };
    let one = unsafe { Array::from_ptr(ffi::mlx_array_new_float(1.0)) };
    mul(&scale_f32(a, 0.5), &add(&erf, &one))
}

// ---------------------------------------------------------------------------
// Reductions, Indexing, Creation
// ---------------------------------------------------------------------------

pub fn argmax(a: &Array, axis: i32, keepdims: bool) -> Array {
    let mut res = Array::empty();
    unsafe { ffi::mlx_argmax_axis(&mut res.ptr, a.ptr, axis, keepdims, default_stream()) };
    res
}

pub fn mean(a: &Array, axes: &[i32], keepdims: bool) -> Array {
    let mut res = Array::empty();
    unsafe {
        ffi::mlx_mean_axes(&mut res.ptr, a.ptr, axes.as_ptr(), axes.len(), keepdims, default_stream())
    };
    res
}

pub fn take(arr: &Array, indices: &Array, axis: i32) -> Array {
    let mut res = Array::empty();
    unsafe { ffi::mlx_take_axis(&mut res.ptr, arr.ptr, indices.ptr, axis, default_stream()) };
    res
}

pub fn zeros(shape: &[i32]) -> Array {
    zeros_dtype(shape, mlx_dtype::MLX_FLOAT32)
}

pub fn zeros_f16(shape: &[i32]) -> Array {
    zeros_dtype(shape, mlx_dtype::MLX_FLOAT16)
}

pub fn zeros_dtype(shape: &[i32], dtype: mlx_dtype) -> Array {
    let mut res = Array::empty();
    unsafe {
        ffi::mlx_zeros(&mut res.ptr, shape.as_ptr(), shape.len(), dtype, default_stream())
    };
    res
}

// ---------------------------------------------------------------------------
// Convolutions
// ---------------------------------------------------------------------------

pub fn conv1d(input: &Array, weight: &Array, stride: i32, padding: i32, groups: i32) -> Array {
    conv1d_dilated(input, weight, stride, padding, 1, groups)
}

pub fn conv1d_dilated(
    input: &Array,
    weight: &Array,
    stride: i32,
    padding: i32,
    dilation: i32,
    groups: i32,
) -> Array {
    let mut res = Array::empty();
    unsafe {
        ffi::mlx_conv1d(
            &mut res.ptr,
            input.ptr,
            weight.ptr,
            stride,
            padding,
            dilation,
            groups,
            default_stream(),
        )
    };
    res
}

#[allow(clippy::too_many_arguments)]
pub fn conv2d(
    input: &Array,
    weight: &Array,
    stride_h: i32,
    stride_w: i32,
    pad_h: i32,
    pad_w: i32,
    groups: i32,
) -> Array {
    let mut res = Array::empty();
    unsafe {
        ffi::mlx_conv2d(
            &mut res.ptr,
            input.ptr,
            weight.ptr,
            stride_h,
            stride_w,
            pad_h,
            pad_w,
            1,
            1,
            groups,
            default_stream(),
        )
    };
    res
}

// ---------------------------------------------------------------------------
// Fused Fast Metal Kernels
// ---------------------------------------------------------------------------

pub fn rms_norm(x: &Array, weight: &Array, eps: f32) -> Array {
    let mut res = Array::empty();
    unsafe { ffi::mlx_fast_rms_norm(&mut res.ptr, x.ptr, weight.ptr, eps, default_stream()) };
    res
}

/// Fused rotary position embedding (`traditional = false` = NeoX rotate-half).
///
/// Workaround for an MLX v0.30.6 Metal `rope_single` bug (`rope.cpp:136`) that
/// launches `grid_dims(dims/2, N, 1)` with `N = H` instead of `B * H` when
/// `T == 1 && B > 1`: fold `(B, H, 1, D)` → `(1, B * H, 1, D)` (zero-copy)
/// around `mlx_fast_rope` and reshape back.
pub fn fast_rope(x: &Array, dims: i32, base: f64, offset: i32) -> Array {
    let fold_batch = x.ndim() == 4 && x.dim(0) > 1 && x.dim(2) == 1;
    let (b, h, d) = if fold_batch {
        (x.dim(0), x.dim(1), x.dim(3))
    } else {
        (0, 0, 0)
    };
    let input = if fold_batch {
        reshape(x, &[1, b * h, 1, d])
    } else {
        x.shallow_clone()
    };
    let mut res = Array::empty();
    let opt_base = mlx_optional_float {
        value: base as f32,
        has_value: true,
    };
    unsafe {
        ffi::mlx_fast_rope(
            &mut res.ptr,
            input.ptr,
            dims,
            false,
            opt_base,
            1.0,
            offset,
            std::ptr::null_mut(),
            default_stream(),
        )
    };
    if fold_batch {
        reshape(&res, &[b, h, 1, d])
    } else {
        res
    }
}

pub fn scaled_dot_product_attention(
    q: &Array,
    k: &Array,
    v: &Array,
    scale: f32,
    mask: Option<&Array>,
) -> Array {
    let mask_mode = if mask.is_some() { MASK_ARRAY } else { MASK_NONE };
    let mask_ptr = mask.map_or(std::ptr::null_mut(), |m| m.ptr);
    let mut res = Array::empty();
    unsafe {
        ffi::mlx_fast_scaled_dot_product_attention(
            &mut res.ptr,
            q.ptr,
            k.ptr,
            v.ptr,
            scale,
            mask_mode.as_ptr(),
            mask_ptr,
            std::ptr::null_mut(),
            default_stream(),
        )
    };
    res
}

pub fn scaled_dot_product_attention_causal(q: &Array, k: &Array, v: &Array, scale: f32) -> Array {
    let mut res = Array::empty();
    unsafe {
        ffi::mlx_fast_scaled_dot_product_attention(
            &mut res.ptr,
            q.ptr,
            k.ptr,
            v.ptr,
            scale,
            MASK_CAUSAL.as_ptr(),
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            default_stream(),
        )
    };
    res
}
