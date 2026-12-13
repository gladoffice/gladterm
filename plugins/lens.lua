-- Lua arrays start at one. GladTerm Copy ranges count Unicode scalars from zero.
-- This small example recognizes one space-delimited HTTPS link per paragraph.
function handle(event)
    if event.kind == "draft" then
        local text = event.text
        if text:sub(1, 7) == "/upper " then text = text:sub(8):upper() end
        return {text = text}
    end

    local blocks = {}
    for _, line in ipairs(event.lines) do
        local style = "body"
        if line:sub(1, 2) == "# " then
            line, style = line:sub(3), "title"
        end
        if line ~= "" then
            local block = {text = line, style = style}
            local first = line:find("https://")
            if first then
                local stop = line:find(" ", first) or (#line + 1)
                block.links = {{utf8.len(line, 1, first - 1), utf8.len(line, 1, stop - 1)}}
            end
            blocks[#blocks + 1] = block
        end
    end
    return {blocks = blocks, readonly = false}
end
