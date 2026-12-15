-- Optional example. Prefer Chinese when the prompt contains Han text.
-- A code sample or Japanese text can also match. Review before sending.
local prefix = "请用中文回答。\n"

function handle(event)
    if event.kind ~= "before_prompt_send" or event.text:sub(1, #prefix) == prefix then
        return {}
    end
    for _, code in utf8.codes(event.text) do
        if code >= 0x4e00 and code <= 0x9fff then
            return {text = prefix .. event.text}
        end
    end
    return {}
end
