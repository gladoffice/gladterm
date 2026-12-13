-- ./gladterm plugin install plugins/status.adapter.lua
-- ./gladterm run status
-- A clean interactive Bash with a per-PTY log of numeric prompt results.
-- No command text, arguments, working directories or terminal output in the log.
function launch(ctx)
    assert(#ctx.args == 0, "Use gladterm run status [--cd DIR] without arguments")
    return {
        argv = {"/bin/bash", "--noprofile", "--norc", "-i"},
        env = {
            GLADTERM_LOG = ctx.events, GLADTERM_N = "0", PS1 = "status$ ",
            PROMPT_COMMAND = [[
_gladterm_result=$?
export -n PROMPT_COMMAND GLADTERM_LOG GLADTERM_N
if (( GLADTERM_N < 8192 )); then
    printf '{"prompt":%d,"status":%d}\n' "$GLADTERM_N" "$_gladterm_result" >> "$GLADTERM_LOG"
    (( GLADTERM_N += 1 ))
fi
]]
        }
    }
end

-- These buttons only edit the local draft. Review on the original screen,
-- paste once, then decide separately whether to press Enter in Bash.
input = {
    templates = {
        {label = "Directory", text = "pwd"},
        {label = "Bash help", text = "help ${selection}"},
        {label = "List files", text = "ls -la"}
    },
    follow_up = {
        {label = "Exit status", text = "What does this exit status tell us?"},
        {label = "Diagnose", text = "Which details would help diagnose this result?"},
        {label = "Reproduce", text = "How could I reproduce this result in a clean shell?"}
    },
    commands = {
        {name = "branch", text = "git branch --show-current"},
        {name = "files", text = "ls -la"},
        {name = "help", text = "help ${selection}"},
        {name = "status", text = "git status --short"}
    },
    review = {program = "bash", prompt = "status$ "}
}

local recent = {}
function handle(event)
    assert(event.kind == "events", "Launch this adapter with gladterm run status")
    for _, record in ipairs(event.records) do
        if record.prompt > 0 then
            table.insert(recent, 1, record)
            if #recent > 8 then table.remove(recent) end
        end
    end
    local blocks = {{text = "Bash  /  Recent results", style = "title"}}
    if #recent == 0 then
        blocks[2] = {text = "Press F6 to run a command in Bash.", style = "body"}
    elseif recent[1].prompt == 8191 then
        blocks[2] = {text = "Recording stopped. Start a new status session.", style = "removed"}
    end
    local sections = {}
    for i, record in ipairs(recent) do
        local ok = record.status == 0
        local id = tostring(record.prompt)
        sections[i] = {
            id = "prompt-" .. id, title = "Prompt " .. id,
            kind = "activity", state = ok and "finished" or "failed", start = #blocks, count = 1
        }
        blocks[#blocks+1] = {
            text = "Exit status " .. record.status, style = ok and "added" or "removed"
        }
    end
    return {
        readonly = false, blocks = blocks, sections = sections,
        composer = {label = "Shell draft", placeholder = "Type / for commands or press Alt 1 for pwd",
                    rows = 3, monospace = true, side = false}
    }
end
