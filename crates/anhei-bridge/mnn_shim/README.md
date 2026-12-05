# MNN / PP-OCRv6 推理 shim

桥本身是 Rust；这里放一个极小的 C++ shim，只做两件事：

1. `anhei_mnn_load_buffer(bytes, size)`：用 `MNN::Interpreter::createFromBuffer` 加载 `.mnn` 模型
   （走内存而不是文件路径，避免 MNN 对非 ASCII 路径的限制）；
2. `anhei_mnn_run(handle, input, shape, dims, ...)`：设置输入张量、跑一次前向、把输出拷回调用方。

OCR 的预处理/后处理（缩放、归一化、DB 概率图取框、CTC 解码）全部在 Rust
（`crates/anhei-bridge/src/ocr_mnn.rs`）。

## 目录约定

```
<crate>/mnn_shim/          本目录：shim 源码与构建脚本（入库）
<root>/runtime/mnn/        运行时目录（不入库，用户自备）：
    anhei_mnn_shim.dll     ← 构建产物
    MNN.dll                ← 用户提供（MNN 官方发行版或原版安装目录里的同名文件）
    PP-OCRv6_tiny_det.mnn  ← PP-OCRv6 检测模型
    PP-OCRv6_tiny_rec.mnn  ← PP-OCRv6 识别模型
    ppocrv6_tiny_dict.txt  ← 识别字典
```

`ANHEI_MNN_DIR` 可以覆盖默认的 `<root>/runtime/mnn`。

## 构建

需要 MSVC（VS 2022/2026 Build Tools 的 C++ 工具链）。脚本会：

1. 用 `gen_def.py` 从 `MNN.dll` 导出表生成 `MNN.def`；
2. 用 `lib.exe` 生成导入库 `MNN.lib`；
3. 用 `cl.exe /LD` 编译出 `anhei_mnn_shim.dll`。

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File .\build.ps1 `
  -MnnDll "C:\path\to\MNN.dll" `
  -OutDir "C:\Users\<you>\Desktop\anhei-miaomiao\runtime\mnn"
```

## 许可与分发

- MNN 采用 Apache-2.0；shim 是本仓库自己的代码（MIT）。
- 仓库**不**分发 `MNN.dll` 与 PP-OCRv6 模型权重，请自行从 MNN 官方发行版或你的合法安装中取得。
- 字典与模型必须来自同一份 PP-OCRv6（字典 6904 行，识别类别 6906 = blank + 字典 + 空格）。

## 已知限制

- 目前每次 `ocrEngine=mnn` 首次调用会加载两个模型（约数百毫秒），之后常驻；
- 检测后处理是轴对齐连通域 + 固定外扩，没有做透视矫正与方向分类，倾斜文本会退化；
- 识别宽度上限 320、检测最长边 960，超长文本会按比例缩小。
