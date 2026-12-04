--!strict
-- 宏与状态能力声明；status.publish 只允许在魔盒环境使用。
local macro = {}
local status = {}

function macro.start(schemeId: string?, useStationaryWhirlwind: boolean?): boolean
    return true
end

function macro.stop(): boolean
    return true
end

function macro.interact(): boolean
    return true
end

function status.publish(phase: string, message: string?): boolean
    return true
end

return { macro = macro, status = status }
