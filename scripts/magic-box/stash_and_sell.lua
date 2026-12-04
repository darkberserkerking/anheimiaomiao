-- 入库并出手：先确认仓库面板，再把可出手物品移入仓库并记录数量。
-- 原创示例；不访问任何远端服务。
local function stash_and_sell()
    local panel = vision.find_text(0, 0, 1280, 800, "仓库", 1200)
    if not panel then
        notify.send("未找到仓库面板，操作取消")
        return 0
    end

    local grid = vision.read_slot_grid(60, 140, 520, 600, 1500)
    local moved = 0
    for _, cell in ipairs(grid.cells) do
        if cell then
            local info = item.classify(cell.text)
            if info and (info.category == "weapon" or info.category == "armor") then
                mouse.click(cell.x, cell.y, "left")
                keyboard.down("Ctrl")
                mouse.click(panel.x, panel.y, "left")
                keyboard.up("Ctrl")
                moved += 1
            end
        end
    end
    notify.send(string.format("已入库 %d 件可出手装备", moved))
    return moved
end

return stash_and_sell()
