-- A small companion that shows what the agent in a pane does.
local hidden = false

local poses = {
    approval = {"ask.png", "Blob waits for your answer"},
    blocked = {"ask.png", "Blob waits for your answer"},
    completed = {"done.webp", "Blob is happy"},
}
local looking = {read = true, search = true}

function on(event)
    if event.id == "hide" then hidden = not hidden end
    if event.id == "pet" then
        local last = saved.get() or {pets = 0}
        saved.set({pets = last.pets + 1})
    end
end

function view(ctx)
    local pose = poses[ctx.status]
    if ctx.status == "working" then
        pose = {looking[ctx.tool] and "look.webp" or "work.webp", "Blob works"}
    end
    pose = pose or {"rest.png", "Blob rests"}
    if ctx.place == "dock" then
        local pets = (saved.get() or {pets = 0}).pets
        return {kind = "column", gap = 8, children = {
            {kind = "text", text = "Blob", style = "heading"},
            {kind = "image", file = pose[1], label = pose[2], height = 96},
            {kind = "text", text = ctx.agent and ctx.status or "No agent", style = "muted"},
            {kind = "button", id = "pet", text = "Pet Blob"},
            {kind = "text", text = "Petted " .. pets .. " times", style = "muted"},
            {kind = "button", id = "hide", text = hidden and "Show in the panes" or "Hide in the panes"},
        }}
    end
    if hidden or not ctx.agent then return nil end
    if ctx.place == "chat-welcome" then
        -- Blob sits above what GladTerm shows here.
        return {kind = "column", gap = 12, align = "center", children = {
            {kind = "image", file = pose[1], label = pose[2], height = 96},
            {kind = "original"},
        }}
    end
    return {
        kind = "image", file = pose[1], label = pose[2],
        height = ctx.place == "status" and 20 or 56,
    }
end
