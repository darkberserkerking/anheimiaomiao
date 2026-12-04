-- 工作流节点示例：查找文字并输出坐标。
-- 仅供本地节点编辑器引用，不访问网络。
local config = {
    text = "确认",
    region = { x = 0, y = 0, width = 1280, height = 800 },
    timeoutMs = 1500,
}

local function run(context)
    local found = vision.find_text(
        config.region.x,
        config.region.y,
        config.region.width,
        config.region.height,
        config.text,
        config.timeoutMs
    )
    return {
        found = found ~= nil,
        text = found and found.text or "",
        output = found,
    }
end

return { run = run }
