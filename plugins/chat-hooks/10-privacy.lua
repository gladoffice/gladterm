-- Example policy, not a detector for every kind of secret.
function handle(event)
    if event.kind == "before_prompt_send" and event.text:find("PRIVATE:") then
        return {block = "Remove the PRIVATE: section before sending."}
    end

    local marker = "private@example.com"
    local text = event.text
    local pieces, start = {}, 1
    while true do
        local first, last = text:find(marker, start)
        if not first then break end
        table.insert(pieces, text:sub(start, first - 1))
        table.insert(pieces, "[email]")
        start = last + 1
    end
    if start == 1 then return {} end
    table.insert(pieces, text:sub(start))
    return {text = table.concat(pieces)}
end
