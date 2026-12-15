-- See plugins/opencode/README.md. The original OpenCode v2 TUI owns all input.
chat = { title = "OpenCode", program = "opencode" }

function launch(ctx)
    assert(#ctx.args == 0, "Start a new session with gladterm run opencode [--cd DIR]")
    local session = string.format("ses_%016x%016x", math.random(0), math.random(0))
    return {
        argv = { "opencode", "--standalone", "--session", session },
        env = {
            OPENCODE_CONFIG_CONTENT = [[{"plugins":["{env:GLADTERM_OPENCODE_PLUGIN}"]}]],
            GLADTERM_OPENCODE_PLUGIN = ctx.plugin_dir .. "/opencode",
            GLADTERM_OPENCODE_SESSION = session,
            GLADTERM_OPENCODE_LOG = ctx.events,
        },
    }
end

local kinds = {
    ["session.created"] = "idle",
    ["session.inbox.enqueued"] = "submitted",
    ["session.execution.started"] = "busy",
    ["session.execution.succeeded"] = "idle",
    ["session.execution.interrupted"] = "interrupted",
    ["session.execution.failed"] = "failed",
    ["session.text.delta"] = "message.delta",
    ["session.text.ended"] = "message",
    ["permission.asked"] = "permission",
    ["permission.replied"] = "resolved",
}

local phases = {
    ["session.tool.input.started"] = "pending",
    ["session.tool.called"] = "in_progress",
    ["session.tool.success"] = "completed",
    ["session.tool.failed"] = "failed",
    ["session.shell.started"] = "in_progress",
}

local tools = {}
function handle(record)
    if record.event == "log.full" then
        error("OpenCode log full. Continue in Terminal or start a new session.")
    end
    local phase = phases[record.event]
    if record.event == "session.shell.ended" then
        phase = record.exit == 0 and "completed" or "failed"
    end
    if phase then
        local name = record.name or tools[record.id] or "Tool"
        tools[record.id] = (phase == "pending" or phase == "in_progress") and name or nil
        return { session = record.session, type = "tool", id = record.id, name = name, phase = phase }
    end
    return { session = record.session, type = kinds[record.event] or "skip",
             id = record.id, text = record.text }
end
