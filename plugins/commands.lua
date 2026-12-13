-- Reader for Bash sessions whose prompt is exactly "$ ". This is a visual
-- convention, not a way to identify commands, permissions or program state.
local function add(blocks, line, kind)
    local style = kind == "card" and "body" or "code"
    if kind == "diff" then
        local first = line:sub(1,1)
        if first == "+" then style = "added" end
        if first == "-" then style = "removed" end
    end
    local block = {text = line, style = style}
    local url = line:find("https://")
    if url then
        local stop = line:find(" ", url) or (#line + 1)
        block.links = {{utf8.len(line, 1, url-1), utf8.len(line, 1, stop-1)}}
    end
    blocks[#blocks+1] = block
end

local function draft(event)
    if event.action == "review_diff" then
        return {text = "Review this diff for regressions and missing tests.\n" .. event.text}
    end
    if event.action == "explain_code" then
        return {text = "Explain how this code works.\n" .. event.text}
    end
    if event.action == "explain" then
        return {text = "Explain this output and suggest a next step. " .. event.text}
    end
    -- Explicit single-line conversion, without executing the result.
    local parts, pos = {}, 1
    while pos <= #event.text do
        local stop = event.text:find("\n", pos) or (#event.text + 1)
        parts[#parts+1] = event.text:sub(pos, stop-1)
        pos = stop+1
    end
    return {text = table.concat(parts, "  /  ")}
end

local buttons = {
    code = {id = "explain_code", label = "Explain code"},
    diff = {id = "review_diff", label = "Review diff"},
}

function handle(event)
    if event.kind == "draft" then return draft(event) end
    local blocks, sections, lines = {}, {}, event.lines
    local i = 1
    while i <= #lines do
        local line = lines[i]
        if line:sub(1, 2) == "$ " and #line > 2 then
            local command = line:sub(3)
            local stop = i+1
            while stop <= #lines and lines[stop] ~= "$" and lines[stop]:sub(1,2) ~= "$ " do
                stop = stop+1
            end
            local last = stop-1
            while last > i and lines[last] == "" do last = last-1 end
            if last == i or utf8.len(command) > 120 then
                add(blocks, line, "code")
                for n=i+1,last do add(blocks, lines[n], "card") end
            else
                local kind = "card"
                if command:sub(1,4) == "cat " then kind = "code" end
                if command:sub(1,8) == "git diff" then kind = "diff" end
                sections[#sections+1] = {
                    id = "command-" .. tostring(#sections+1), kind = kind,
                    title = command, start = #blocks, count = last-i,
                    actions = {buttons[kind]}
                }
                for n=i+1,last do add(blocks, lines[n], kind) end
            end
            i = stop
        else
            if line ~= "" then add(blocks, line, "card") end
            i = i+1
        end
    end
    return {
        blocks = blocks, sections = sections, readonly = false,
        composer = {
            label = "Command notes", rows = 5, monospace = true, side = true,
            placeholder = "Quote an output block or type a question"
        },
        actions = {
            {id = "explain", label = "Explain"},
            {id = "join", label = "One line"}
        }
    }
end
