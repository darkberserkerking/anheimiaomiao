# 模板目录

把 `.bmp` 模板放在这里，供回环桥的截图匹配接口使用：

```powershell
# 先抓一张整屏（写到 <root>/shots/），用于裁切模板
Invoke-RestMethod -Method Post http://127.0.0.1:17890/api/capture

# 再用任意画图工具从截图里裁出目标区域，另存为 24/32 位 BMP：
#   data/templates/logo.bmp

# 匹配（threshold 可选，默认 0.8；region 可选，缺省全屏）
$body = '{"template":"logo.bmp","threshold":0.85,"region":{"x":0,"y":0,"width":800,"height":600}}'
Invoke-RestMethod -Method Post -Uri http://127.0.0.1:17890/api/vision/find `
  -ContentType 'application/json' -Body $body
```

返回：

```json
{"ok":true,"found":true,"x":412.0,"y":233.0,"width":64.0,"height":32.0,
 "confidence":0.97,"template":"logo.bmp","frame":{"width":1707,"height":1067}}
```

约束（由 `crates/anhei-bridge/src/match_template.rs` 强制）：

- 只接受 `data/templates/` 下的**文件名**，不允许任何路径成分；
- 只支持 `.bmp`、8 MiB 以内；
- 模板不能大于画面；
- `region × 模板像素` 超过 2 亿时拒绝执行，避免误传全屏大模板把进程卡住。

未命中返回 `found:false`，不是错误；参数非法才返回 `ok:false`。
