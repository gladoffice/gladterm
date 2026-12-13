-- Draft templates for a code review. No command is sent by this script.
local templates = {
    review = "Review the following change for correctness and suggest tests. ",
    explain = "Explain how this works and name one failure case. ",
}

-- A hunk owns its own options. Only an explicit Add to draft sends fields.
local review = {
    id = "hunk", label = "Review",
    fields = {
        {id = "focus", label = "Review focus", kind = "choice",
         options = {"Correctness", "Performance", "Readability"}},
        {id = "tests", label = "Suggest tests", kind = "toggle", checked = true},
        {id = "notes", label = "Additional context", kind = "text",
         placeholder = "Optional constraints or questions"},
    },
}

local hunk_actions = {
    review,
    {id = "plan", label = "Test plan"},
    {id = "explain_hunk", label = "Explain", fields = {
        {id = "audience", label = "Audience", kind = "choice",
         options = {"New contributor", "Maintainer"}},
        {id = "question", label = "Question", kind = "text", placeholder = "What needs clarification?"},
    }},
}

-- Read only the ranges printed by Git. A cropped viewport may omit lines.
local function range(s)
    local comma = s:find(",")
    local first = tonumber(comma and s:sub(1, comma-1) or s)
    local count = 1
    if comma then count = tonumber(s:sub(comma+1)) end
    if not first or not count then return end
    if count == 0 then return "Empty", count end
    if count == 1 then return "Line " .. first, count end
    return "Lines " .. first .. "–" .. (first + count - 1), count
end

local function facts(text)
    local split = text:find(" +", 5)
    local stop = text:find(" @@", 5)
    if not split or not stop then return {} end
    local before, old = range(text:sub(5, split-1))
    local after, new = range(text:sub(split+2, stop-1))
    if not before or not after then return {} end
    local info = {
        {label = "Before", value = before},
        {label = "After", value = after},
        {label = "Net lines", value = (new > old and "+" or "") .. (new - old)},
    }
    local context = text:sub(stop+4)
    if #context > 0 and utf8.len(context) <= 160 then
        info[#info+1] = {label = "Hunk context", value = context, wide = true}
    end
    return info
end

function handle(event)
    if event.kind == "draft" then
        local text = event.text
        if event.action == "hunk" then
            local f = event.fields
            local prompt = "Review this change. Focus on " .. f.focus .. "."
            if f.tests then prompt = prompt .. " Suggest tests." end
            if f.notes ~= "" then prompt = prompt .. "\n" .. f.notes end
            return {text = prompt .. "\n" .. text}
        elseif event.action == "plan" then
            return {text = "Suggest a focused test plan for this change.\n" .. text}
        elseif event.action == "explain_hunk" then
            local f = event.fields
            local prompt = "Explain this change for a " .. f.audience .. "."
            if f.question ~= "" then prompt = prompt .. "\n" .. f.question end
            return {text = prompt .. "\n" .. text}
        elseif event.action == "clear_prefix" then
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

    local blocks, sections, hunk = {}, {}, nil
    for _, text in ipairs(event.lines) do
        local mark = text:sub(1,1)
        if text:sub(1,4) == "@@ -" then
            hunk = {id="hunk-"..#sections, title="Changes", kind="diff",
                    start=#blocks, count=0, facts=facts(text), actions=hunk_actions}
            sections[#sections+1] = hunk
        elseif mark ~= "+" and mark ~= "-" and mark ~= " " and mark ~= "\\" then
            hunk = nil
        end
        if hunk then
            local style = mark == "+" and "added" or mark == "-" and "removed" or "code"
            blocks[#blocks+1] = {style=style, text=text}
            hunk.count = hunk.count + 1
        elseif text ~= "" then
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
        blocks = blocks, sections = sections, readonly = false,
        actions = {
            {id = "review", label = "Review"},
            {id = "explain", label = "Explain"},
            {id = "clear_prefix", label = "Remove prefix"},
        },
    }
end
