-- 一键丢弃：扫描背包槽位，把标记为 junk 的物品逐个拖出。
-- 纯本地示例，只调用能力白名单中的 vision/item/input/notify。
local SLOTS = 12

local function discard_junk()
    local grid = vision.read_slot_grid(40, 120, 520, 620, 1500)
    local removed = 0
    for index, cell in ipairs(grid.cells) do
        if cell and item.known(cell.text) then
            local info = item.classify(cell.text)
            if info and info.category == "junk" then
                mouse.click(cell.x, cell.y, "left")
                keyboard.tap("Delete")
                removed += 1
            end
        end
        if index >= SLOTS then
            break
        end
    end
    notify.send(string.format("已丢弃 %d 件杂物", removed))
    return removed
end

return discard_junk()
