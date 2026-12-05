//! 动态加载 MNN 推理 shim（`anhei_mnn_shim.dll`）与它的 `MNN.dll`。
//!
//! 仓库不分发 MNN 二进制与 PP-OCRv6 模型：把 shim、`MNN.dll`、两个 `.mnn` 与字典
//! 一起放进 `ANHEI_MNN_DIR`（默认 `<root>/runtime/mnn`）即可启用；缺失时由调用方回退。

#![cfg(windows)]

use std::ffi::c_void;
use std::path::{Path, PathBuf};

use windows_sys::Win32::System::LibraryLoader::{
    GetProcAddress, LoadLibraryW, SetDllDirectoryW,
};

type LoadBufferFn = unsafe extern "C" fn(*const c_void, usize) -> *mut c_void;
type RunFn = unsafe extern "C" fn(
    *mut c_void,
    *const f32,
    *const i32,
    i32,
    *mut *mut f32,
    *mut i32,
    *mut i32,
    *mut i32,
) -> i32;
type FreeOutputFn = unsafe extern "C" fn(*mut f32);
type FreeFn = unsafe extern "C" fn(*mut c_void);

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(std::iter::once(0)).collect()
}

/// 模型目录：`ANHEI_MNN_DIR` 优先，否则 `<root>/runtime/mnn`。
pub fn model_dir(root: &Path) -> PathBuf {
    match std::env::var("ANHEI_MNN_DIR") {
        Ok(value) if !value.trim().is_empty() => PathBuf::from(value),
        _ => root.join("runtime").join("mnn"),
    }
}

pub const DET_FILE: &str = "PP-OCRv6_tiny_det.mnn";
pub const REC_FILE: &str = "PP-OCRv6_tiny_rec.mnn";
pub const DICT_FILE: &str = "ppocrv6_tiny_dict.txt";
pub const SHIM_FILE: &str = "anhei_mnn_shim.dll";
pub const RUNTIME_FILE: &str = "MNN.dll";

/// 目录是否齐全；返回缺失的文件名列表（空表示可用）。
pub fn missing_files(dir: &Path) -> Vec<String> {
    [SHIM_FILE, RUNTIME_FILE, DET_FILE, REC_FILE, DICT_FILE]
        .iter()
        .filter(|name| !dir.join(name).is_file())
        .map(|name| (*name).to_owned())
        .collect()
}

/// 一个已加载的 MNN 模型会话。
pub struct MnnModel {
    handle: *mut c_void,
    run: RunFn,
    free_output: FreeOutputFn,
    free_model: FreeFn,
}

// 句柄本身只是指针；所有调用由上层串行化。
unsafe impl Send for MnnModel {}

impl MnnModel {
    /// 把目录加入 DLL 搜索路径并预加载 `MNN.dll`，再加载并运行一次 shim。
    pub fn load(dir: &Path, model_file: &str) -> Result<Self, String> {
        let shim_path = dir.join(SHIM_FILE);
        let runtime_path = dir.join(RUNTIME_FILE);
        let model_path = dir.join(model_file);
        if !shim_path.is_file() {
            return Err(format!("缺少 {}", shim_path.display()));
        }
        if !runtime_path.is_file() {
            return Err(format!("缺少 {}", runtime_path.display()));
        }
        if !model_path.is_file() {
            return Err(format!("缺少 {}", model_path.display()));
        }
        unsafe {
            let directory = wide(&dir.to_string_lossy());
            // 让 shim 的依赖（MNN.dll）能从同目录解析。
            let _ = SetDllDirectoryW(directory.as_ptr());
            let runtime = wide(&runtime_path.to_string_lossy());
            let runtime_module = LoadLibraryW(runtime.as_ptr());
            if runtime_module.is_null() {
                return Err(format!("加载 {} 失败", runtime_path.display()));
            }
            let shim = wide(&shim_path.to_string_lossy());
            let module = LoadLibraryW(shim.as_ptr());
            if module.is_null() {
                return Err(format!("加载 {} 失败", shim_path.display()));
            }
            let load = resolve::<LoadBufferFn>(module, b"anhei_mnn_load_buffer\0")?;
            let run = resolve::<RunFn>(module, b"anhei_mnn_run\0")?;
            let free_output = resolve::<FreeOutputFn>(module, b"anhei_mnn_free_output\0")?;
            let free_model = resolve::<FreeFn>(module, b"anhei_mnn_free\0")?;
            // 走内存加载：MNN 的 C++ 文件接口不认非 ASCII 路径，Rust 这边自己读文件。
            let bytes = std::fs::read(&model_path)
                .map_err(|error| format!("读取模型失败 {}：{error}", model_path.display()))?;
            let handle = load(bytes.as_ptr() as *const c_void, bytes.len());
            if handle.is_null() {
                return Err(format!("MNN 加载模型失败：{}", model_path.display()));
            }
            Ok(Self {
                handle,
                run,
                free_output,
                free_model,
            })
        }
    }

    /// 运行一次推理，返回 (数据, 形状)。
    pub fn run(&self, input: &[f32], shape: &[i32]) -> Result<(Vec<f32>, Vec<i32>), String> {
        let mut output: *mut f32 = std::ptr::null_mut();
        let mut count = 0i32;
        let mut dims = 0i32;
        let mut out_shape = [0i32; 8];
        let code = unsafe {
            (self.run)(
                self.handle,
                input.as_ptr(),
                shape.as_ptr(),
                shape.len() as i32,
                &mut output,
                &mut count,
                out_shape.as_mut_ptr(),
                &mut dims,
            )
        };
        if code != 0 || output.is_null() || count <= 0 {
            return Err(format!("MNN 推理失败（code={code}）"));
        }
        let data = unsafe { std::slice::from_raw_parts(output, count as usize) }.to_vec();
        unsafe { (self.free_output)(output) };
        Ok((data, out_shape[..dims.max(0) as usize].to_vec()))
    }
}

impl Drop for MnnModel {
    fn drop(&mut self) {
        if !self.handle.is_null() {
            unsafe { (self.free_model)(self.handle) };
            self.handle = std::ptr::null_mut();
        }
    }
}

unsafe fn resolve<T: Copy>(module: *mut c_void, name: &[u8]) -> Result<T, String> {
    let export = GetProcAddress(module, name.as_ptr());
    match export {
        Some(function) => Ok(std::mem::transmute_copy(&function)),
        None => Err(format!(
            "shim 缺少导出：{}",
            String::from_utf8_lossy(&name[..name.len().saturating_sub(1)])
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::{missing_files, model_dir};
    use std::fs;
    use std::path::Path;

    #[test]
    fn model_dir_honors_env_or_root() {
        let root = Path::new("C:/demo");
        let dir = model_dir(root);
        assert!(dir.ends_with("runtime") || dir.ends_with("mnn"));
    }

    #[test]
    fn missing_files_lists_absent_entries() {
        let dir = std::env::temp_dir().join(format!("anhei-mnn-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("dir");
        let missing = missing_files(&dir);
        assert_eq!(missing.len(), 5);
        fs::write(dir.join(super::DICT_FILE), "a\nb\n").expect("write");
        assert_eq!(missing_files(&dir).len(), 4);
        let _ = fs::remove_dir_all(&dir);
    }
}
