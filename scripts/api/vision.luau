--!strict
-- 魔盒/工作流共享的视觉能力声明（仅声明，不联网）。
export type Found = {
    x: number,
    y: number,
    width: number,
    height: number,
    confidence: number,
    text: string,
}

local vision = {}

function vision.find_text(x: number, y: number, w: number, h: number, text: string, timeoutMs: number?): Found?
    return nil
end

function vision.wait_text_gone(x: number, y: number, w: number, h: number, text: string, timeoutMs: number?): boolean
    return true
end

function vision.read_text(x: number, y: number, w: number, h: number, timeoutMs: number?): string
    return ""
end

function vision.read_slot_grid(x: number, y: number, w: number, h: number, timeoutMs: number?): { occupied: number, cells: { any } }
    return { occupied = 0, cells = {} }
end

return vision
