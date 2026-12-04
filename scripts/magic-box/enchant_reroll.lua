-- 自动附魔：读取装备词缀，按权重表选择候选并提交附魔。
-- 纯本地原创示例，只使用能力白名单中的 vision / item / input / notify。
local WEIGHTS = {
    ["affix.crit_chance"] = 3,
    ["affix.crit_damage"] = 3,
    ["affix.attack_speed"] = 2,
    ["affix.vulnerable_damage"] = 2,
}

local function best_candidate(offers)
    local best, best_weight = nil, 0
    for _, offer in ipairs(offers) do
        local weight = WEIGHTS[offer.affixId] or 1
        if weight > best_weight then
            best, best_weight = offer, weight
        end
    end
    return best
end

local function enchant_reroll()
    vision.find_text("附魔", 0, 0, 1920, 1080, 1200)
    local offers = item.candidates()
    local pick = best_candidate(offers)
    if not pick then
        notify.send("没有可用的附魔候选")
        return 0
    end
    mouse.click(pick.x, pick.y, "left")
    keyboard.tap("Enter")
    notify.send(string.format("已选择附魔：%s", pick.affixId))
    return 1
end

return enchant_reroll()
