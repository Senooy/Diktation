//! Safe RAII wrapper around `mlx_array`.

use std::ffi::c_void;

use super::ffi::{self, mlx_array, mlx_dtype};

pub struct Array {
    pub(crate) ptr: mlx_array,
}

unsafe impl Send for Array {}
unsafe impl Sync for Array {}

impl Array {
    pub(crate) unsafe fn from_ptr(ptr: mlx_array) -> Self {
        assert!(!ptr.is_null(), "mlx_array pointer is null");
        Self { ptr }
    }

    pub(crate) fn empty() -> Self {
        let ptr = unsafe { ffi::mlx_array_new() };
        Self { ptr }
    }

    pub fn from_slice_f32(data: &[f32]) -> Self {
        let shape = [data.len() as i32];
        let ptr = unsafe {
            ffi::mlx_array_new_data(
                data.as_ptr() as *const c_void,
                shape.as_ptr(),
                1,
                mlx_dtype::MLX_FLOAT32,
            )
        };
        unsafe { Self::from_ptr(ptr) }
    }

    pub fn from_data_f32(data: &[f32], shape: &[i32]) -> Self {
        assert_eq!(
            data.len(),
            shape.iter().product::<i32>() as usize,
            "data length does not match shape product"
        );
        let ptr = unsafe {
            ffi::mlx_array_new_data(
                data.as_ptr() as *const c_void,
                shape.as_ptr(),
                shape.len() as i32,
                mlx_dtype::MLX_FLOAT32,
            )
        };
        unsafe { Self::from_ptr(ptr) }
    }

    pub fn from_bytes(bytes: &[u8], shape: &[i32], dtype: mlx_dtype) -> Self {
        let ptr = unsafe {
            ffi::mlx_array_new_data(
                bytes.as_ptr() as *const c_void,
                shape.as_ptr(),
                shape.len() as i32,
                dtype,
            )
        };
        unsafe { Self::from_ptr(ptr) }
    }

    pub fn from_slice_i32(data: &[i32]) -> Self {
        let shape = [data.len() as i32];
        let ptr = unsafe {
            ffi::mlx_array_new_data(
                data.as_ptr() as *const c_void,
                shape.as_ptr(),
                1,
                mlx_dtype::MLX_INT32,
            )
        };
        unsafe { Self::from_ptr(ptr) }
    }

    pub fn from_data_i32(data: &[i32], shape: &[i32]) -> Self {
        assert_eq!(data.len(), shape.iter().product::<i32>() as usize);
        let ptr = unsafe {
            ffi::mlx_array_new_data(
                data.as_ptr() as *const c_void,
                shape.as_ptr(),
                shape.len() as i32,
                mlx_dtype::MLX_INT32,
            )
        };
        unsafe { Self::from_ptr(ptr) }
    }

    pub fn ndim(&self) -> usize {
        unsafe { ffi::mlx_array_ndim(self.ptr) }
    }

    pub fn dtype(&self) -> mlx_dtype {
        unsafe { ffi::mlx_array_dtype(self.ptr) }
    }

    pub fn dim(&self, axis: i32) -> i32 {
        let n = self.ndim();
        let shape_ptr = unsafe { ffi::mlx_array_shape(self.ptr) };
        assert!(!shape_ptr.is_null(), "mlx_array_shape returned null");
        let idx = if axis >= 0 {
            axis as usize
        } else {
            (n as i32 + axis) as usize
        };
        assert!(idx < n, "axis {} out of range for ndim {}", axis, n);
        unsafe { *shape_ptr.add(idx) }
    }

    pub fn size(&self) -> usize {
        unsafe { ffi::mlx_array_size(self.ptr) }
    }

    pub fn shape(&self) -> Vec<i32> {
        let n = self.ndim();
        let shape_ptr = unsafe { ffi::mlx_array_shape(self.ptr) };
        if shape_ptr.is_null() || n == 0 {
            return vec![];
        }
        unsafe { std::slice::from_raw_parts(shape_ptr, n).to_vec() }
    }

    pub fn eval(&self) {
        unsafe { ffi::mlx_array_eval(self.ptr) };
    }

    pub fn to_vec_f32(&self) -> Vec<f32> {
        self.eval();
        let n = self.size();
        let ptr = unsafe { ffi::mlx_array_data_float32(self.ptr) };
        assert!(!ptr.is_null(), "mlx_array_data_float32 returned null");
        unsafe { std::slice::from_raw_parts(ptr, n).to_vec() }
    }

    pub fn to_vec_u32(&self) -> Vec<u32> {
        self.eval();
        let n = self.size();
        let ptr = unsafe { ffi::mlx_array_data_uint32(self.ptr) };
        assert!(!ptr.is_null(), "mlx_array_data_uint32 returned null");
        unsafe { std::slice::from_raw_parts(ptr, n).to_vec() }
    }

    pub fn shallow_clone(&self) -> Self {
        let mut new = Self::empty();
        unsafe { ffi::mlx_array_set(&mut new.ptr, self.ptr) };
        new
    }
}

/// Evaluate several arrays synchronously in one pass.
pub fn eval_all(arrays: &[&Array]) {
    if arrays.is_empty() {
        return;
    }
    let vec = unsafe { ffi::mlx_vector_array_new() };
    for a in arrays {
        unsafe { ffi::mlx_vector_array_append_value(vec, a.ptr) };
    }
    unsafe {
        ffi::mlx_eval(vec);
        ffi::mlx_vector_array_free(vec);
    }
}

/// Schedule asynchronous GPU evaluation of several arrays without blocking the CPU.
pub fn async_eval_all(arrays: &[&Array]) {
    if arrays.is_empty() {
        return;
    }
    let vec = unsafe { ffi::mlx_vector_array_new() };
    for a in arrays {
        unsafe { ffi::mlx_vector_array_append_value(vec, a.ptr) };
    }
    unsafe {
        ffi::mlx_async_eval(vec);
        ffi::mlx_vector_array_free(vec);
    }
}

impl Drop for Array {
    fn drop(&mut self) {
        unsafe { ffi::mlx_array_free(self.ptr) };
    }
}
