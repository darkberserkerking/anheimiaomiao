-- 工作流节点示例：本地系统通知。
-- notify.send 固定走系统通道；不包含任何远端路由参数。
local config = {
    content = "工作流已完成",
}

local function run(context)
    local ok = notify.send(config.content)
    return { notified = ok, content = config.content }
end

return { run = run }
