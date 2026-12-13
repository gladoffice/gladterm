-- Match issue numbers in the visible text. The form only edits a local draft.
local fields = {
    {id = "focus", label = "Question", kind = "choice",
     options = {"Next steps", "Risks"}},
    {id = "notes", label = "Additional context", kind = "text",
     placeholder = "Optional details to include"},
}

local function issues(line, remaining)
    local links = {}
    local pos, offset = 1, 0
    while #links < remaining do
        local first = line:find("#", pos)
        if not first then break end
        local stop = first + 1
        while stop <= #line and line:byte(stop) >= 48 and line:byte(stop) <= 57 do
            stop = stop + 1
        end
        -- Lua searches bytes. Count the prefix once, then advance over ASCII.
        local start = offset + utf8.len(line, pos, first - 1)
        offset, pos = start + stop - first, stop
        if stop > first + 1 and (stop > #line or (" .,;:!?)"):find(line:sub(stop, stop))) then
            links[#links + 1] = {
                start = start, stop = offset, id = "issue", label = "Ask",
                copy = true, fields = fields,
            }
        end
    end
    return links
end

function handle(event)
    if event.kind == "draft" then
        if event.action ~= "issue" then return {text = event.text} end
        local f = event.fields
        local question = f.focus == "Risks" and "What could go wrong with " or "What is next for "
        local notes = f.notes == "" and "" or "\n" .. f.notes
        return {text = question .. event.text .. "?" .. notes}
    end

    local blocks, remaining = {}, 64
    for _, line in ipairs(event.lines) do
        if line ~= "" then
            local links = issues(line, remaining)
            remaining = remaining - #links
            blocks[#blocks + 1] = {text = line, style = "markdown", links = links}
        end
    end
    return {blocks = blocks, readonly = false}
end
