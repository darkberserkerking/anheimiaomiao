--!strict
-- 通知能力声明：固定路由到本机系统通知，不接受远端通道参数。
local notify = {}

export type SendOptions = {
    summary: string?,
}

function notify.send(content: string, options: SendOptions?): boolean
    return true
end

return notify
