-- Use with --events FILE. One JSON object per line, e.g.
-- {"task":"Build","status":"running","progress":60,"detail":"Compiling"}
-- {"task":"Build","status":"done","detail":"Finished"}
local order, latest = {}, {}
local states = {pending="pending", running="running", done="finished", failed="failed", blocked="attention"}
function handle(event)
    assert(event.kind == "events", "Choose a task log with --events FILE")
    for _, task in ipairs(event.records) do
        assert(type(task.task)=="string" and type(task.detail)=="string", "Check task and detail fields")
        if not latest[task.task] then order[#order+1] = task.task end
        latest[task.task] = task
    end
    local blocks, sections = {{text = "Task log", style = "title"}}, {}
    for i, name in ipairs(order) do
        local task = latest[name]
        sections[i] = {
            id="task-"..i, title=name, kind="activity", start=#blocks, count=1,
            state=states[task.status] or "unknown", progress=task.progress
        }
        blocks[#blocks+1] = {text=task.detail, style="markdown"}
    end
    return {readonly=true,blocks=blocks,sections=sections}
end
