-- 工作流节点示例：条件分支。
-- 返回 true/false 由 IR 的 true/false 端口决定后续路径。
local config = {
    path = "found",
    equals = true,
}

local function run(context)
    local value = context and context[config.path]
    local result = value == config.equals
    return { result = result }
end

return { run = run }
