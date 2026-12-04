-- 自动回火：对已附魔装备执行回火，最多重试到次数上限。
-- 纯本地原创示例，只使用能力白名单中的 vision / item / input / notify。
local MAX_ATTEMPTS = 5

local function temper_forge()
    local attempts = 0
    while attempts < MAX_ATTEMPTS do
        attempts += 1
        local button = vision.find_text("回火", 0, 0, 1920, 1080, 800)
        if not button then
            notify.send("未找到回火入口，已停止")
            return attempts - 1
        end
        mouse.click(button.x, button.y, "left")
        local confirm = vision.find_text("确认", 0, 0, 1920, 1080, 800)
        if confirm then
            mouse.click(confirm.x, confirm.y, "left")
            notify.send(string.format("第 %d 次回火完成", attempts))
            return attempts
        end
        notify.send("回火确认超时，重试")
    end
    notify.send(string.format("回火达到上限 %d 次", MAX_ATTEMPTS))
    return 0
end

return temper_forge()
