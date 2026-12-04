--!strict
-- 魔盒/工作流共享的键鼠能力声明；窗口与进程能力不在本文件暴露。
local keyboard = {}
local mouse = {}

function keyboard.tap(key: string): boolean
    return true
end

function keyboard.down(key: string): boolean
    return true
end

function keyboard.up(key: string): boolean
    return true
end

function keyboard.text(content: string): boolean
    return true
end

function mouse.click(x: number, y: number, button: string?): boolean
    return true
end

function mouse.move(x: number, y: number, speed: number?): boolean
    return true
end

function mouse.scroll(delta: number): boolean
    return true
end

return { keyboard = keyboard, mouse = mouse }
