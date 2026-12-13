-- Draft templates for a code review. No command is sent by this script.
local templates = {
    review = "Review the following change for correctness and suggest tests. ",
    explain = "Explain how this works and name one failure case. ",
}

function handle(event)
    if event.kind == "draft" then
        local text = event.text
        if event.action == "clear_prefix" then
            for _, prefix in pairs(templates) do
                if text:sub(1, #prefix) == prefix then
                    return {text = text:sub(#prefix + 1)}
                end
            end
        elseif event.action then
            text = templates[event.action] .. text
        elseif text:sub(1, 7) == "/upper " then
            text = text:sub(8):upper()
        end
        return {text = text}
    end

    local blocks = {}
    for _, text in ipairs(event.lines) do
        if text ~= "" then
            local style = "body"
            if text:sub(1, 2) == "# " then
                style, text = "title", text:sub(3)
            elseif text:sub(1, 1) == "+" then
                style = "added"
            elseif text:sub(1, 1) == "-" then
                style = "removed"
            end
            blocks[#blocks + 1] = {style = style, text = text}
        end
    end
    return {
        blocks = blocks, readonly = false,
        actions = {
            {id = "review", label = "Review"},
            {id = "explain", label = "Explain"},
            {id = "clear_prefix", label = "Remove prefix"},
        },
    }
end
